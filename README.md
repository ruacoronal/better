<p align="center"><img src="varlik/simge.svg" width="112" alt="Better logosu"></p>
<h1 align="center">Better</h1>
<p align="center">Windows için hızlı fotoğraf, video ve PDF görüntüleyici, medya merkezi</p>

![Medya merkezi](varlik/ekran.png)

## İndir

[Son sürümden](../../releases/latest) `Better-Kurulum-1.2.0.exe` dosyasını indirip açın. Yalnızca sizin hesabınıza kurulur, yönetici izni istemez. Kurmadan kullanmak isterseniz zip dosyasını bir klasöre çıkarın.

Program imzalı değildir; SmartScreen uyarırsa **Ek bilgi → Yine de çalıştır** deyin. Windows 11'de (x64) denendi.

## Neler var

- **Fotoğraf:** JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, SVG, EXR, HDR, PSD, RAW ve daha fazlası; döndürme, kırpma, dışa aktarma ve türe özel araçlar.
- **PDF:** sayfa şeridi, yakınlaştırınca net kalan metin, parola desteği, sayfaları PNG ya da JPEG yapma.
- **Video ve ses:** mpv tabanlı oynatıcı; altyazı ayarları, yayın kalitesi seçimi, kesme, GIF, MP3 ve MP4'e çevirme.
- **Listeler:** M3U, M3U8, PLS ve XSPF; gruplar, arama ve kanal logoları.
- **Medya merkezi:** buzlu cam arayüz, açık ve koyu tema; fare, klavye ve oyun kolu.

HEIC ve HEVC için Windows'un kendi codec paketleri gerekir. DRM korumalı yayınlar açılmaz.

Kısayollar ve ayrıntılar: [BENIOKU.md](BENIOKU.md)

## Derleme

Gerekenler: Rust (`x86_64-pc-windows-gnu`), Python 3 ve [mpv-winbuild](https://github.com/zhongfly/mpv-winbuild) sayfasındaki LGPL `mpv-dev` paketinden `libmpv-2.dll`.

```
python paketle.py yol\libmpv-2.dll
```

Çıktılar `dagitim` klasörüne yazılır.

## Kullanılan bileşenler

[mpv](https://mpv.io) ve [FFmpeg](https://ffmpeg.org) (LGPL 2.1+, ayrı DLL), [Inter](https://rsms.me/inter/) (OFL 1.1), [Phosphor Icons](https://phosphoricons.com) (MIT). Rust kütüphanelerinin lisansları kurulumdaki `lisanslar` klasöründedir.

## Lisans

Better'ın kendi kodu [MIT](LICENSE) lisanslıdır. Yukarıdaki bileşenler kendi lisanslarıyla dağıtılır.
