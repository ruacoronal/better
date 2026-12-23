# Better: Android

Telefon ve tablet için hızlı, internetsiz fotoğraf galerisi. Kotlin ve Jetpack Compose ile yazılmış native bir uygulamadır; WebView kullanmaz ve internet izni istemez. Android 11 ve üstünde çalışır.

- **Galeri:** tarihe göre zaman çizelgesi, geçmiş yıllarda bugün, iki parmakla sıklık, sürükleyerek çoklu seçim, albümler, etiketler, puan, favoriler, arama, gizleme ve telefon kilidiyle açılan gizli bölüm, 30 günlük çöp kutusu.
- **Görüntüleyici:** büyük fotoğraflarda yakınlaştırınca net kalan görüntü, çekim bilgileri, ışık dağılımı, QR ve barkod okuma, slayt gösterisi.
- **Düzenleyici:** ışık ve renk ayarları, filtreler, kırpma, çizim, ok, kutu, yazı, alan gizleme. Özgün dosya değişmez, her kayıt yeni bir kopyadır.
- **Video:** oynatma, hız, altyazı, küçük pencere, kare kaydetme, kesme.
- **Araçlar:** aynı ve benzer fotoğrafları bulma, kolaj, dönüştürme, konum ve kamera bilgisi olmadan paylaşma.

## Derleme

JDK 21, Android SDK (platform 37.1, build-tools 37.0.0) ve Gradle 9.9 gerekir.

```
gradle :app:testDebugUnitTest :app:lintDebug
gradle :app:assembleRelease
```

Yayın APK'sı şimdilik deneme anahtarıyla imzalanır. Mağazaya koymadan ya da sürekli güncellenecek biçimde dağıtmadan önce kalıcı bir imza anahtarı gerekir; anahtar değişince eski kurulumun üstüne güncelleme yapılamaz.

## Denemeler

Yalnızca öykünücüde ya da boş bir telefonda çalıştırın: betikler deneme fotoğrafları ekler ve siler.

```
python testler/ornek.py <örnek klasörü> [cihaz]
python testler/akis.py [akış…]
python testler/hiz.py
```
