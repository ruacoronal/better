# Değişiklikler / Changes

## 1.6.0

**Türkçe**

- **Çizim modu (D):** basınca duyarlı kalem, kurşun kalem, kaligrafi, fosforlu, püskürtme, neon ve silgi; şekiller, aynalı çizim, titreme giderme, renk seçici ve katmanlar.
- **Düzenleme (E):** serbest kırpma ve ufuk düzeltme, eğriler, beyaz dengesi, gölge ve ışık, keskinlik, gürültü azaltma, leke ve kırmızı göz giderme, canlı histogram, geri alma adımları.
- **İşaretleme (M):** ok, kutu, metin, numara, vurgulama; bulanıklaştırma, pikselleştirme ve örtme. Gizlenen alan kopyada geri getirilemez, küçük resimde ve üst veride kalmaz.
- **Hazır ayarlar ve filigran:** düzenleme adla kaydedilir, başka fotoğraflara ve toplu işe uygulanır.
- **Kitaplık:** çekim tarihine göre zaman çizelgesi, albümler, etiketler ve arama. Dosyalar yerinden oynamaz.
- **Aynı ve benzer fotoğraflar:** gruplar yan yana gösterilir, iyisi nedeniyle önerilir. Better kendiliğinden seçmez ve silmez.
- Dört fotoğrafa kadar yan yana karşılaştırma.
- Aynı sürücüdeki taşıma, dosyalar arasında durdurulabilir.
- PDF yazdırırken ve tüm sayfaları PNG yaparken her sayfadaki çizim, işaret ve örtülen yerler çıktıya işlenir.

**English**

- **Drawing mode (D):** pressure-sensitive pen, pencil, calligraphy, highlighter, airbrush, neon and eraser; shapes, mirror drawing, a stabilizer, a color picker and layers.
- **Editing (E):** free crop and leveling, curves, white balance, shadows and highlights, sharpening, noise reduction, spot and red-eye removal, a live histogram and undo steps.
- **Markup (M):** arrow, box, text, numbers and highlight; blur, pixelate and cover. Hidden areas cannot be recovered from the copy, its thumbnail or its metadata.
- **Presets and watermarks:** save an edit under a name and apply it to other photos or a batch.
- **Library:** a timeline by capture date, albums, tags and search. Files stay where they are.
- **Duplicate and similar photos:** groups are shown side by side and the better one is suggested with a reason. Better never selects or deletes on its own.
- Compare up to four photos side by side.
- Moving files within a drive can be stopped between files.
- Printing a PDF or saving all its pages as PNG now includes the drawings, marks and covered areas on every page.

## 1.5.3

**Türkçe**

- Başka sürücüye taşırken kaynak disk ulaşılamaz olursa hiçbir kopya silinmez; hepsinin yeri söylenir.
- Taşıma sürerken program kapanırsa, taşınmış fotoğrafların yıldızları ve videoların izleme geçmişi yeni yerlerine geçer.

**English**

- If the source disk becomes unreachable while files are being moved to another drive, no copy is deleted and Better says where each one is.
- If Better closes during a move, the ratings and watch history of the files already moved follow them to the new folder.

## 1.5.2

**Türkçe**

- Başka sürücüye taşıma durdurulunca RAW+JPEG çifti ayrılmaz: önce bütün eşler kopyalanır, kaynaklar ancak hepsi güvendeyse silinir. Eski yerine dönemeyen dosya olursa yeri söylenir.
- Puan dosyası okunamadığı için puan, taşınan ya da yeniden adlandırılan dosyayla gidemezse bildirilir.
- Ayarlar kaydedilemiyorsa program kapanmadan önce söyler; ikinci kapatma yine de kapatır.
- Fotoğrafın zaten bulunduğu klasör başka yazılışla seçilirse fotoğraf "(2)" adını almaz.
- Kaydedilemeyen video karesi boş dosya bırakmaz.
- Kılavuza Ultra HDR fotoğraflar ve çevrilen TIFF sayfaları için açıklama eklendi.

**English**

- Stopping a move to another drive no longer splits a RAW+JPEG pair: every companion is copied first, and the sources are removed only when all copies are safe. If a file cannot be moved back, Better says where it is.
- Better tells you when a rating could not follow a moved or renamed file because the ratings file could not be read.
- If the settings cannot be saved, Better says so before it closes; closing again quits anyway.
- Choosing the folder a photo is already in, spelled differently, no longer renames the photo to "(2)".
- A video frame that could not be saved no longer leaves an empty file.
- The manual now covers Ultra HDR photos and pages converted from TIFF.

## 1.5.1

**Türkçe**

- Arama, yıldız süzgeci ya da gruplama değişince görünmeyen fotoğraflar seçimden çıkar; silme, taşıma, adlandırma ve puanlama onlara uygulanmaz.
- "Kopyasını kaydet" özgün dosyanın yerine yazamaz. Aynı anda biten işler birbirinin çıktısını ezmez.
- Puan, ayar ya da geçmiş dosyası bir an okunamazsa üstüne boş kayıt yazılmaz.
- Sürücüler arası taşımada kaynak silinemezse, tek nüsha kalan kopya artık silinmez.
- Taşıma ve adlandırmada `.xmp`, `.aae` ve RAW+JPEG eşi fotoğrafla birlikte gider.
- Toplu dönüştürme PDF, çizgi roman ve TIFF'in bütün sayfalarını çevirir.
- Başarısız geri alma yeniden denenebilir. Çok sayıda dosya silinirken ya da açılırken pencere donmaz.
- Çizgi roman dosyaları yalnızca zip, rar, 7z ve tar olarak açılır; arşiv başka program çalıştıramaz.
- Bozuk XCF ve büyük arşiv sayfaları belleği dolduramaz.
- "Kişisel bilgileri sil" JPEG'in arkasına eklenen görüntü ve videoyu da atar; temiz kopya yan dönmez.
- Hızlı dönüştürme ve boyut küçültme çekim bilgisini korur (konum dahil; Düzenle bölümünden kapatılabilir).
- Ekran kartı sürücüsü yenilenince program geri gelir; art arda kayıpta durur, yarım dosya bırakmaz.
- Ekran okuyucu ve sesle yazma metin kutularına yazabilir. Kalan Türkçe metinler İngilizce arayüze çevrildi.

**English**

- Photos hidden by search, the star filter or grouping leave the selection, so delete, move, rename and rate no longer touch them.
- "Save a copy" cannot replace the original. Jobs that finish together no longer overwrite each other's output.
- A ratings, settings or history file that cannot be read for a moment is no longer replaced with an empty one.
- When moving between drives, the new copy is kept if it is the only one left.
- `.xmp`, `.aae` and the other half of a RAW+JPEG pair follow the photo when it is moved or renamed.
- Batch conversion converts every page of a PDF, comic or TIFF.
- A failed undo can be retried. The window stays responsive while many files are deleted or opened.
- Comic files open only as zip, rar, 7z and tar; an archive cannot start other programs.
- Damaged XCF files and very large archive pages cannot exhaust memory.
- "Remove personal info" also drops images and videos appended to a JPEG, and the clean copy keeps its direction.
- Quick conversion and size reduction keep the shot details (including location; can be turned off under Edit).
- Better comes back after the graphics driver restarts, stops after repeated losses, and leaves no partial files.
- Screen readers and dictation can type into text boxes. Remaining Turkish texts were translated in the English interface.

## 1.5.0, 1.4.0, 1.3.0

Bu sürümler ayrıca yayınlanmadı; değişiklikleri sonraki sürümlerin içindedir. / These versions were not released separately; later versions include them.

- **1.5.0:** İngilizce arayüz, dosya işleri (taşıma, kopyalama, adlandırma, geri alma, puan, karşılaştırma, toplu dönüştürme), yazdırma, CBZ/CBR, XCF, EMF/WMF, ekran okuyucu ve klavye desteği. / English interface, file management (move, copy, rename, undo, ratings, compare, batch conversion), printing, CBZ/CBR, XCF, EMF/WMF, screen reader and keyboard support.
- **1.4.0:** Ayarlar'dan güncelleme. / Updates from Settings.
- **1.3.0:** Müzik çalar: kapak, sözler, etiket düzenleme, ekolayzer, kesme ve dönüştürme. / Music player: covers, lyrics, tag editing, equalizer, cutting and converting.

## 1.2.0 (2026-12-22)

- PDF görüntüleyici. / PDF viewer.

## 1.1.0 (2026-12-22)

- Yayınlanan ilk sürüm: fotoğraf ve video görüntüleyici, medya merkezi, kurulum programı. / First public release: photo and video viewer, media center, installer.
