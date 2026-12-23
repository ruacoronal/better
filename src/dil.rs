//! Arayüz dili: Türkçe ya da İngilizce. Her metin kullanıldığı yerde iki dilde durur;
//! yalnızca sabit tablolardaki adlar ile karşılaştırılan hata metinleri aşağıdaki sözlükten çevrilir.
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);
pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}
/// 1 Türkçe, 2 İngilizce, 0 Windows'un görüntü dili. `BETTER_DIL` sınamada önceliklidir.
pub fn set(v: u8) {
    let v = std::env::var("BETTER_DIL").ok().and_then(|v| v.parse().ok()).unwrap_or(v);
    let on = match v {
        1 => false,
        2 => true,
        // Birincil dil 0x1F Türkçedir; öteki bütün dillerde İngilizce gösterilir.
        _ => unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff != 0x1f },
    };
    EN.store(on, Ordering::Relaxed);
}
pub fn tr(t: &'static str, e: &'static str) -> &'static str {
    if en() { e } else { t }
}
/// İki dilli `format!`.
#[macro_export]
macro_rules! trf {
    ($t:literal, $e:literal $(, $($a:tt)*)?) => {
        if $crate::dil::en() { $crate::dil::one(format!($e $(, $($a)*)?)) } else { format!($t $(, $($a)*)?) }
    };
}
/// İngilizcede tekil: "1 files" → "1 file".
pub fn one(s: String) -> String {
    const W: [&str; 11] = ["items", "files", "songs", "photos", "videos", "documents", "pages", "frames", "minutes", "days", "channels"];
    if !s.contains("1 ") {
        return s;
    }
    let mut o = String::with_capacity(s.len());
    let mut last = "";
    for (i, w) in s.split(' ').enumerate() {
        let k = w.trim_end_matches([',', '.']);
        let one = last == "1" && W.contains(&k);
        if i > 0 {
            o.push(' ');
        }
        if one {
            o.push_str(&k[..k.len() - 1]);
            o.push_str(&w[k.len()..]);
        } else {
            o.push_str(w);
        }
        last = w.trim_start_matches('(');
    }
    o
}
const D: &[(&str, &str)] = &[
    ("Albüm", "Album"),
    ("Albüm sanatçısı", "Album artist"),
    ("Ana Sayfa", "Home"),
    ("Ara", "Search"),
    ("Arşiv bozuk ya da desteklenmiyor.", "The archive is damaged or not supported."),
    ("Ayarlar", "Settings"),
    ("Bas", "Bass"),
    ("Batı (1252)", "Western (1252)"),
    ("Belgeler", "Documents"),
    ("Besteci", "Composer"),
    ("Bit eşlem", "Bitmap"),
    ("Bu PDF parola korumalı.", "This PDF is password-protected."),
    ("Bu görüntü, bilgisayarın boş belleğine sığmayacak kadar büyük.", "This image is too large for the computer's free memory."),
    ("Bu metafile dosyası bozuk, açılamadı.", "This metafile is damaged and couldn't be opened."),
    ("Dengeli", "Balanced"),
    ("Disk no", "Disc no."),
    ("Dizinli", "Indexed"),
    ("Düz", "Flat"),
    ("Elektronik", "Electronic"),
    ("En iyi", "Best"),
    ("Fotoğraflar", "Photos"),
    ("GIMP dosyası bozuk ya da eksik", "The GIMP file is damaged or incomplete"),
    ("Gri", "Grayscale"),
    ("Hızlı", "Fast"),
    ("Kiril (1251)", "Cyrillic (1251)"),
    ("Klasik", "Classical"),
    ("Konuşma", "Speech"),
    ("Müzik", "Music"),
    ("Otomatik", "Automatic"),
    ("Parola yanlış. Yeniden deneyin.", "Wrong password. Try again."),
    ("Parça no", "Track no."),
    ("Sanatçı", "Artist"),
    ("TV ve Listeler", "TV and Lists"),
    ("Tiz", "Treble"),
    ("Tür", "Genre"),
    ("Türkçe (1254)", "Turkish (1254)"),
    ("Videolar", "Videos"),
    ("Vokal", "Vocal"),
    ("Yorum", "Comment"),
    ("Yıl", "Year"),
    ("Çift ton", "Duotone"),
    ("Çok kanallı", "Multichannel"),
    ("İşlem durduruldu, yarım dosya bırakılmadı", "Task stopped; no unfinished file was left behind"),
    ("Şarkı", "Song"),
];
/// Tablodaki adın ya da hata metninin seçili dildeki karşılığı.
pub fn late(s: &str) -> &str {
    if !en() {
        return s;
    }
    D.iter().find(|d| d.0 == s).map_or(s, |d| d.1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn singular() {
        let o = |s: &str| super::one(s.into());
        assert_eq!(o("1 files copied"), "1 file copied");
        assert_eq!(o("11 files, 1 items, 21 songs"), "11 files, 1 item, 21 songs");
        assert_eq!(o("Track 1 Files"), "Track 1 Files");
    }
}
