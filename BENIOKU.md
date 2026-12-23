# Better

[English](MANUAL.md)

Windows için hızlı fotoğraf, video ve PDF görüntüleyici, video oynatıcı, müzik çalar ve medya merkezi.

## Ayarlar

Medya merkezinde kenar çubuğundaki **Ayarlar** ya da her yerden `Ctrl+,`: tema, pencere düğmeleri, kitaplık klasörleri, oynatma ve altyazı. Dil de burada seçilir (Türkçe ya da İngilizce); seçilmezse Windows'un dili kullanılır.

## Kurulum

`Better-Kurulum-1.6.0.exe` dosyasını açıp **Kur** deyin. Yalnızca sizin hesabınıza kurulur, yönetici izni istemez. Başlat menüsüne ve Windows'un **Birlikte aç** listesine eklenir. Yeni sürümü aynı şekilde üstüne kurabilirsiniz.

**Güncelleme:** Ayarlar → Güncelleme → **Güncellemeleri denetle**. Yeni sürüm iner, doğrulanır ve siz **Kur ve yeniden başlat** deyince kurulur. İsterseniz günde bir kez kendiliğinden denetler; bu seçenek kapalı gelir. Kurmadan kullanılan kopyalar yalnızca haber verir. 1.3.0 ve öncesinde bu bölüm yoktur, bir kez elle kurmak gerekir.

Kaldırmak için: Windows Ayarları → Uygulamalar → Yüklü uygulamalar → Better.

**Kurmadan kullanmak için** zip'i kalıcı bir klasöre çıkarıp `Better.exe`'yi açın; `libmpv-2.dll` aynı klasörde durmalıdır. Klasörü taşırsanız yeni yerinden bir kez açın.

Çift tıklamayla açılması için: dosyaya sağ tık → **Birlikte aç** → **Başka bir uygulama seç** → **Better** → **Her zaman**. Windows bu seçimi yalnızca size bırakır.

Program imzalı değildir; ilk açılışta Windows SmartScreen uyarı gösterebilir.

## Neler açar

- **Fotoğraf:** JPEG, PNG, GIF, WebP, TIFF, HEIC, AVIF, JPEG XL, SVG, PSD, XCF, EXR, HDR, ICO, BMP, TGA, QOI, EMF, WMF ve benzerleri
- **RAW:** CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2 ve diğer makine biçimleri
- **Belge:** PDF ve PDF uyumlu kaydedilmiş Illustrator (.ai) dosyaları
- **Çizgi roman:** CBZ, CB7, CBT ve CBR (CBR gerçek dosyalarla denenmedi)
- **Ses:** MP3, M4A, AAC, FLAC, ALAC, WAV, AIFF, OGG, Opus, WMA, WavPack, APE ve FFmpeg'in tanıdığı diğerleri
- **Video:** MP4, MKV, MOV, AVI, WebM, TS ve FFmpeg'in tanıdığı diğerleri
- **Liste ve yayın:** M3U, M3U8, PLS, XSPF; HLS, DASH, RTSP, UDP. Kodi biçimindeki User-Agent ve Referer ekleri de çalışır.
- **Altyazı:** SRT, ASS, SSA, VTT, SUB, SUP ve diğerleri. Videoyla aynı adlı dosya kendiliğinden yüklenir.

## Türe özel araçlar (T)

| Tür | Araçlar |
| --- | --- |
| JPEG | Kayıpsız döndürme, konum ve kişisel bilgi silme, hedef boyuta küçültme |
| PNG | Saydam kenarları kırpma, simge (.ico) yapma, kişisel bilgi silme |
| GIF, APNG, WebP | Kare kare gezinme, hız, kareleri çıkarma, MP4'e çevirme |
| RAW | Gömülü JPEG'i çıkarma, algılayıcı verisini işleme |
| PSD | Katmanları tek tek görme ve kaydetme |
| SVG | İstenen ölçüde PNG, kodu kopyalama, simge yapma |
| EXR, HDR | Pozlama ayarı |
| PDF | Genişliğe sığdırma, sayfaya gitme, bir sayfayı 300 dpi PNG ya da JPEG, tüm sayfaları PNG yapma |
| Ses | Etiket, kapak ve söz düzenleme; A–B aralığını kayıpsız kesme; MP3, M4A, Opus, OGG, FLAC, ALAC ve WAV'a tek tek ya da liste hâlinde çevirme; ses düzeyini ölçme ve eşitleme |
| Video | Kare kaydetme, A–B aralığı, kayıpsız kesme, GIF, MP3, MP4 (boyut ve bit hızı seçimiyle) |

## Dosya işleri

- **Seçim:** `G` ile tüm dosyaları açın; fotoğrafın köşesindeki işaretle ya da `Insert` ile seçin. Alttaki çubuk seçilenleri puanlar, yeniden adlandırır, taşır, kopyalar, dönüştürür ya da siler.
- **Dönüştür ve küçült:** Seçili fotoğrafları istediğiniz klasöre JPEG, WebP, PNG ya da HEIC kopyası olarak yazar. PDF, çizgi roman ve TIFF bütün sayfalarıyla ayrı bir klasöre çevrilir; hareketli görüntülerin yalnızca ilk karesi alınır. Hiçbir dosyanın üzerine yazmaz.
- **Eş dosyalar:** Fotoğraf taşınırken ya da yeniden adlandırılırken aynı adlı `.xmp` ve `.aae` düzenleme kayıtları ile RAW+JPEG (ya da HEIC) çiftinin öteki yarısı da birlikte gider. Silme ve kopyalama yalnızca seçtiğiniz dosyaya uygulanır.
- **Geri alma (Ctrl+Z):** Adlandırma, taşıma, kopyalama ve silme geri alınır. Kilitli olduğu için geri alınamayan dosya yeniden denenebilir.
- **Karşılaştırma (K):** İki fotoğrafı aynı yakınlıkta yan yana gösterir.
- **Puanlar (Ctrl+0…5):** Better'ın ayar klasöründe durur, dosyaya yazılmaz; başka programlar görmez.
- **Yazdırma (Ctrl+P):** Fotoğraf ve PDF.

## Çizim (D)

- **Fırçalar:** kalem, kurşun kalem, kaligrafi, fosforlu, püskürtme, neon ve silgi. Her fırça kendi kalınlığını ve koyuluğunu hatırlar.
- **Basınçlı kalem:** kalınlık ve koyuluk basınca göre değişir; kalemin arkasındaki silgi tanınır.
- **Renk:** 24 hazır renk, kendi renginiz ya da fotoğraftan alınan renk.
- **Biçimler:** çizgi, ok, dikdörtgen ve elips. Shift kare, daire ya da 45 derecelik çizgi yapar. Aynalı çizim ve titreme giderme vardır.
- **Katmanlar:** en çok 8 katman; sıraları, koyulukları ve görünürlükleri değişir. Silgi yalnız seçili katmanı siler, fotoğrafa dokunmaz.
- Ctrl ile sürüklemek fotoğrafı kaydırır, tekerlek yakınlaştırır. Çizim **Kopyasını kaydet** ile tam çözünürlükte yeni dosyaya basılır; özgün dosya değişmez.

## Müzik

- **Sözler (S):** Dosyanın içindeki ya da şarkıyla aynı adlı `.lrc` dosyasındaki sözler. Zamanlıysa çalarken ilerler; bir satıra tıklayınca oraya gider.
- **Çalma sırası (Q):** Klasördeki şarkılar arka arkaya, arada boşluk olmadan çalar. `K` karıştırır, `L` listeyi ya da şarkıyı tekrarlar.
- **Ses (E):** 10 bantlı ekolayzer ve hazır ayarlar, denge, perde, kulaklık için yumuşatma, mono, gece modu, vokal azaltma, şarkılar arası ses farkını giderme (ReplayGain) ve çıkış aygıtı.
- **Etiketler (D):** Şarkı, sanatçı, albüm, yıl, tür, parça no, kapak ve sözler. Değişiklik özgün dosyaya yazılır; önce kopyada denenip doğrulanır.
- **Uyku zamanlayıcısı:** 15–90 dakika sonra ya da şarkı bitince durur.
- Medya merkezinin **Müzik** bölümü şarkıları albüme, sanatçıya ve klasöre göre gösterir.

## Kısayollar

| Tuş | İşlev |
| --- | --- |
| Ctrl+H | Medya merkezi |
| Ctrl+O, Ctrl+U | Dosya aç, adres ya da liste aç |
| ← → | Önceki / sonraki (videoda 5 saniye) |
| Tekerlek, ↑ ↓, Boşluk | PDF'te kaydırma; sayfanın sonunda sıradaki sayfa (Ctrl+tekerlek yakınlaştırır) |
| ← →, Home, End, Ctrl+G | PDF'te önceki, sonraki, ilk, son ya da istenen sayfa |
| W | PDF'i genişliğe sığdır |
| Ctrl+← → | PDF açıkken önceki / sonraki dosya |
| G | Tüm dosyalar |
| I, E, D, M, T | Fotoğrafta bilgi, düzenle, çiz, işaretle, araçlar |
| [ ], X | Çizerken kalınlık, silgi |
| S | Altyazı ayarları (müzikte sözler) |
| Q, E, D | Müzikte çalma sırası, ses ayarları, etiketler |
| K, L | Müzikte karıştır, tekrarla |
| F | Tam ekran |
| Ctrl+T | Hep üstte tut |
| F2, F7, F8 | Yeniden adlandır, klasöre taşı, klasöre kopyala |
| Del, Ctrl+Z | Çöp kutusu, geri al |
| Ctrl+0…5 | Puan ver |
| K, Ctrl+P | Fotoğrafta yan yana karşılaştır, yazdır |
| Tab, Shift+Tab, F6 | Denetimler arasında gez (Enter ya da Boşluk çalıştırır, oklar kaydırıcıyı ayarlar) |
| F1 | Tüm kısayollar |

## Bilmeniz gerekenler

- HEIC ve HEVC fotoğraflar ile RAW işleme, Windows'taki codec paketlerini kullanır. Eksikse Microsoft Store'dan "HEIF Image Extensions" ve "Raw Image Extension" kurulmalıdır. RAW önizlemesi için gerekmez.
- PDF sayfalarını Windows'un kendi çizicisi gösterir. Metin seçme, arama, bağlantılar ve form doldurma yoktur. Parolalar kaydedilmez.
- WMA, APE gibi bazı ses türlerinin etiketleri yalnızca okunur. WavPack'e kapak eklenemez. FLAC yeniden kodlamadan kesilemez; Dönüştür bölümünden FLAC seçerek kesebilirsiniz, FLAC'ta bu da kalite kaybettirmez. MIDI çalınmaz.
- Dışa aktarılan kopyalar sRGB'ye çevrilir. Çekim bilgisi, varsa konumla birlikte, JPEG, PNG ve WebP kopyalarda korunur; hızlı dönüştürme ve boyut küçültmede de böyledir. Düzenle bölümünden kapatılabilir. Toplu işte TIFF'ten çevrilen sayfalar da belgenin çekim bilgisini taşır. TIFF, BMP ve HEIC kopyalarda, kaydedilen video karelerinde ve tek tek çıkarılan sayfalarda bulunmaz.
- HDR görüntüler standart ekrana göre, pozlama ayarıyla gösterilir; gerçek HDR çıkışı yoktur.
- Kişisel bilgisi silinen Ultra HDR fotoğraf (JPEG) HDR kazanç haritasını da yitirir: harita dosyanın sonuna eklenmiş ikinci bir görüntüdür ve onunla birlikte atılır. Kopya her ekranda standart parlaklıkta görünür, özgün dosya değişmez.
- Taşıma sürerken kapatırsanız program işin durmasını en çok 5 saniye bekler. İş daha uzun sürerse dosyalar kaybolmaz ama taşınmış olanların yıldızı ve izleme geçmişi eski yerlerine kayıtlı kalabilir.
- DRM korumalı yayınlar açılmaz.
- Silinen dosyalar Geri Dönüşüm Kutusu'na gider; kutusu olmayan sürücülerde (ağ, bazı USB bellekler) Windows kalıcı silmeden önce sorar. Düzenlemeler kopya olarak kaydedilir ve özgün dosyanın yerine yazılamaz; yalnızca "Yönü kayıpsız kaydet" ile müzik etiketlerini ve ses düzeyini kaydetmek özgün dosyayı değiştirir.
- Ayarlar `%APPDATA%\Better` klasöründedir. Program yalnızca açtığınız adreslere, listelerdeki kanal logolarına ve güncelleme denetlenirken GitHub'a bağlanır. "Konumu haritada aç" düğmesi konumu tarayıcınızda openstreetmap.org adresine gönderir.

## Kaynaktan derleme

Rust (`x86_64-pc-windows-gnu`) ve Python 3 gerekir:

    python paketle.py <libmpv-2.dll yolu>

Kullanılan açık kaynak bileşenlerin lisansları `lisanslar` klasöründedir.
