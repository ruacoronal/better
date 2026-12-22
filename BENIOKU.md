# Better

Windows için hızlı fotoğraf, video ve PDF görüntüleyici, oynatıcı ve medya merkezi.

## Ayarlar

Medya merkezinde kenar çubuğundaki **Ayarlar** ya da her yerden `Ctrl+,`: tema, pencere düğmeleri, kitaplık klasörleri, oynatma ve altyazı.

## Kurulum

`Better-Kurulum-1.2.0.exe` dosyasını açıp **Kur** deyin. Yalnızca sizin hesabınıza kurulur, yönetici izni istemez. Başlat menüsüne ve Windows'un **Birlikte aç** listesine eklenir. Yeni sürümü aynı şekilde üstüne kurabilirsiniz.

Kaldırmak için: Windows Ayarları → Uygulamalar → Yüklü uygulamalar → Better.

**Kurmadan kullanmak için** zip'i kalıcı bir klasöre çıkarıp `Better.exe`'yi açın; `libmpv-2.dll` aynı klasörde durmalıdır. Klasörü taşırsanız yeni yerinden bir kez açın.

Çift tıklamayla açılması için: dosyaya sağ tık → **Birlikte aç** → **Başka bir uygulama seç** → **Better** → **Her zaman**. Windows bu seçimi yalnızca size bırakır.

Program imzalı değildir; ilk açılışta Windows SmartScreen uyarı gösterebilir.

## Neler açar

- **Fotoğraf:** JPEG, PNG, GIF, WebP, TIFF, HEIC, AVIF, JPEG XL, SVG, PSD, EXR, HDR, ICO, BMP, TGA, QOI ve benzerleri
- **RAW:** CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2 ve diğer makine biçimleri
- **Belge:** PDF ve PDF uyumlu kaydedilmiş Illustrator (.ai) dosyaları
- **Video ve ses:** MP4, MKV, MOV, AVI, WebM, TS, MP3, FLAC, Opus ve FFmpeg'in tanıdığı diğerleri
- **Liste ve yayın:** M3U, M3U8, PLS, XSPF; HLS, DASH, RTSP, UDP. Kodi biçimindeki User-Agent ve Referer ekleri de çalışır.
- **Altyazı:** SRT, ASS, SSA, VTT, SUB, SUP ve diğerleri. Videoyla aynı adlı dosya kendiliğinden yüklenir.

## Türe özel araçlar (T)

| Tür | Araçlar |
| --- | --- |
| JPEG | Kayıpsız döndürme, konum ve kişisel bilgi silme, hedef boyuta küçültme |
| PNG | Saydam kenarları kırpma, simge (.ico) yapma |
| GIF, APNG, WebP | Kare kare gezinme, hız, kareleri çıkarma, MP4'e çevirme |
| RAW | Gömülü JPEG'i çıkarma, algılayıcı verisini işleme |
| PSD | Katmanları tek tek görme ve kaydetme |
| SVG | İstenen ölçüde PNG, kodu kopyalama, simge yapma |
| EXR, HDR | Pozlama ayarı |
| PDF | Genişliğe sığdırma, sayfaya gitme, sayfaları 300 dpi PNG ya da JPEG yapma |
| Video | Kare kaydetme, A–B aralığı, kayıpsız kesme, GIF, MP3, MP4 (boyut ve bit hızı seçimiyle) |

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
| I, E, T | Bilgi, düzenle, araçlar |
| S | Altyazı ayarları |
| F | Tam ekran |
| F1 | Tüm kısayollar |

## Bilmeniz gerekenler

- HEIC ve HEVC fotoğraflar ile RAW işleme, Windows'taki codec paketlerini kullanır. Eksikse Microsoft Store'dan "HEIF Image Extensions" ve "Raw Image Extension" kurulmalıdır. RAW önizlemesi için gerekmez.
- PDF sayfalarını Windows'un kendi çizicisi gösterir. Metin seçme, arama, bağlantılar ve form doldurma yoktur. Parolalar kaydedilmez.
- DRM korumalı yayınlar açılmaz.
- Silinen dosyalar Geri Dönüşüm Kutusu'na gider. Düzenlemeler kopya olarak kaydedilir; yalnızca "Yönü kayıpsız kaydet" özgün dosyayı değiştirir.
- Ayarlar `%APPDATA%\Better` klasöründedir. Program yalnızca açtığınız adreslere ve listelerdeki kanal logolarına bağlanır. "Konumu haritada aç" düğmesi konumu tarayıcınızda openstreetmap.org adresine gönderir.

## Kaynaktan derleme

Rust (`x86_64-pc-windows-gnu`) ve Python 3 gerekir:

    python paketle.py <libmpv-2.dll yolu>

Kullanılan açık kaynak bileşenlerin lisansları `lisanslar` klasöründedir.
