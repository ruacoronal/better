# Better: Android

Telefon ve tablet için hızlı, internetsiz fotoğraf galerisi. Kotlin ve Jetpack Compose ile yazılmış native bir uygulamadır; WebView kullanmaz ve internet izni istemez. Uygulamanın kodu MIT lisanslıdır; yazı ve nesne tanıma için Google'ın kapalı kaynak ML Kit kitaplığını içerir ([şartları](https://developers.google.com/ml-kit/terms)). Android 11 ve üstünde çalışır.

- **Galeri:** Yıllar, Aylar ve Tümü görünümleri, sağda ay ve yıllara atlayan tarih çubuğu, süzme ve sıralama, geçmiş yıllarda bugün, iki parmakla sıklık, sürükleyerek çoklu seçim, albümler, etiketler, puan, favoriler, arama, gizleme ve telefon kilidiyle açılan gizli bölüm, 30 günlük çöp kutusu.
- **Koleksiyonlar:** etkinlikler, yerler, fotoğrafların içindekiler (köpek, plaj, yemek…), selfieler, hareketli fotoğraflar, ağır çekimler, belgeler, fişler. Tanıma telefonda yapılır, Ayarlar'dan kapatılabilir. Yer adları uygulamanın içindeki şehir listesine göre yaklaşıktır.
- **Görüntüleyici:** kaydırdıkça fotoğrafı değiştiren şerit, büyük fotoğraflarda yakınlaştırınca net kalan görüntü, çekim bilgileri, ışık dağılımı, açıklama, tarih düzeltme, hareketli fotoğraf oynatma, QR ve barkod okuma, yazdırma, slayt gösterisi.
- **Sticker:** bir nesnenin üstüne basılı tutunca arka plandan ayrılır; kopyalanır, paylaşılır, saydam PNG ya da sticker olur. Stickerlar WhatsApp paketine ve düzenleyiciye eklenebilir.
- **Fotoğraftaki yazı:** seçme, kopyalama, aramada bulma; bağlantı, telefon ve e-posta adresini açma. Latin alfabesiyle yazılmış metinleri tanır.
- **Düzenleyici:** ışık ve renk ayarları, filtreler, kırpma, çizim, ok, kutu, yazı, sticker, alan gizleme, otomatik düzeltme, renk ayarlarını başka fotoğraflara uygulama. Özgün dosya değişmez, her kayıt yeni bir kopyadır.
- **Video:** oynatma, hız, altyazı, küçük pencere, kare kaydetme, kesme.
- **Araçlar:** aynı ve benzer fotoğrafları bulma, kolaj, dönüştürme, konum ve kamera bilgisi olmadan paylaşma.

## Derleme

JDK 21, Android SDK (platform 37.1, build-tools 37.0.0) ve Gradle 9.9 gerekir.

```
gradle :app:testDebugUnitTest :app:lintDebug
gradle :app:assembleRelease
```

Yayın APK'sı yalnızca 64 bit ARM telefonlar içindir (2017 sonrası telefonların çoğu). x86_64 öykünücüde denemek için `BETTER_ABI=x86_64` ile derleyin.

Yayın APK'sı şimdilik deneme anahtarıyla imzalanır. Mağazaya koymadan ya da sürekli güncellenecek biçimde dağıtmadan önce kalıcı bir imza anahtarı gerekir; anahtar değişince eski kurulumun üstüne güncelleme yapılamaz.

## Denemeler

Yalnızca öykünücüde ya da boş bir telefonda çalıştırın: betikler deneme fotoğrafları ekler ve siler.

```
python testler/ornek.py <örnek klasörü> [cihaz]
python testler/akis.py [akış…]
python testler/hiz.py
```

`sticker`, `yazi` ve `tani` akışları için `testler/ornekciz.ps1 <klasör>` ile örnek resimleri çizdirip klasörü `YENI` ortam değişkeniyle verin.
