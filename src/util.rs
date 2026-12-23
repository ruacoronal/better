//! Küçük yardımcılar: metin, biçimleme, zaman, ayar dosyası.
use crate::trf;
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub fn wpath(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}
pub fn pcw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}

pub fn fmt_size(b: u64) -> String {
    let f = b as f64;
    let (v, u) = if b < 1024 {
        return trf!("{b} bayt", "{b} bytes");
    } else if b < 1 << 20 {
        (f / 1024.0, "KB")
    } else if b < 1 << 30 {
        (f / 1048576.0, "MB")
    } else {
        (f / 1073741824.0, "GB")
    };
    let s = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", if crate::dil::en() { s } else { s.replace('.', ",") })
}
/// Saniyeyi 1:02:03 biçiminde yazar.
pub fn fmt_time(t: f64) -> String {
    let t = if t.is_finite() { t.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
pub fn fmt_num(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if crate::dil::en() { s } else { s.replace('.', ",") }
}
pub fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}
pub fn ext_of(p: &Path) -> String {
    p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// `klasör/ad-ek.uzanti` üretir; varsa sonuna sayı ekler, asla üzerine yazmaz.
pub fn sibling(p: &Path, suffix: &str, ext: &str) -> PathBuf {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = p.parent().unwrap_or(Path::new("."));
    let mut out = dir.join(format!("{stem}{suffix}.{ext}"));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem}{suffix} {n}.{ext}"));
        n += 1;
    }
    out
}

pub use crate::guvenli::write_atomic;

/// Veriyi satır bloklarına bölüp çekirdeklere dağıtır.
pub fn par_rows<F: Fn(usize, &mut [u8]) + Sync>(data: &mut [u8], stride: usize, f: F) {
    if stride == 0 || data.is_empty() {
        return;
    }
    let rows = data.len() / stride;
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    if data.len() < 1 << 20 || n < 2 {
        for (y, row) in data.chunks_mut(stride).enumerate() {
            f(y, row);
        }
        return;
    }
    let per = rows.div_ceil(n);
    std::thread::scope(|s| {
        for (i, part) in data.chunks_mut(per * stride).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (j, row) in part.chunks_mut(stride).enumerate() {
                    f(i * per + j, row);
                }
            });
        }
    });
}

/// Tarih: FILETIME yerine SystemTime üzerinden yerel saat.
pub fn fmt_date(t: std::time::SystemTime) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let d = match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d,
        Err(_) => return String::new(),
    };
    let ticks = d.as_secs() * 10_000_000 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut a, mut b) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut a);
        let _ = SystemTimeToTzSpecificLocalTime(None, &a, &mut b);
    }
    const AY: [&str; 12] = ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
    let ay = if crate::dil::en() { ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] } else { AY };
    format!("{} {} {} {:02}:{:02}", b.wDay, ay[(b.wMonth.clamp(1, 12) - 1) as usize], b.wYear, b.wHour, b.wMinute)
}

/// Basit anahtar=değer ayarları (%APPDATA%\Better\ayarlar.ini).
/// Sınama kipi: pencere ekranın dışında, görev çubuğunda görünmeden ve odak almadan açılır.
pub fn hidden() -> bool {
    std::env::var_os("BETTER_ARKADA").is_some()
}
pub const OFF: i32 = -30000;
pub struct Settings {
    pub path: PathBuf,
    map: std::collections::BTreeMap<String, String>,
    /// Bu pencerede değişen, henüz diske yazılmamış anahtarlar.
    dirty: std::cell::RefCell<std::collections::BTreeSet<String>>,
}
impl Settings {
    pub fn load() -> Self {
        let base = std::env::var_os("BETTER_AYAR").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from).unwrap_or_default();
        let dir = base.join("Better");
        let old = base.join("Vitrin");
        // Program önceden Vitrin adını taşıyordu: ayarlar ve izleme geçmişi yeni klasöre kopyalanır.
        if !dir.exists() && old.is_dir() && std::fs::create_dir_all(&dir).is_ok() {
            for f in std::fs::read_dir(&old).into_iter().flatten().flatten().filter(|f| f.path().is_file()) {
                let _ = std::fs::copy(f.path(), dir.join(f.file_name()));
            }
        }
        let path = dir.join("ayarlar.ini");
        let map = Self::read(&path).unwrap_or_default();
        Self { path, map, dirty: Default::default() }
    }
    fn read(p: &Path) -> std::io::Result<std::collections::BTreeMap<String, String>> {
        let t = crate::guvenli::read_text(p)?;
        Ok(t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect())
    }
    pub fn num(&self, k: &str, d: f64) -> f64 {
        self.map.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.map.get(k).map(|s| s.as_str())
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.map.insert(k.into(), v.to_string());
        self.dirty.borrow_mut().insert(k.into());
    }
    /// Diskteki güncel hâlin üstüne yalnızca burada değişenleri yazar: açık pencereler birbirinin ayarını geri almaz.
    pub fn save(&self) -> std::io::Result<()> {
        let mut d = self.dirty.borrow_mut();
        if d.is_empty() {
            return Ok(());
        }
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        crate::guvenli::locked("ayar", || {
            // Okunamayan ayarların üstüne yazılmaz; değişiklik bir sonraki kayda kalır.
            let mut m = Self::read(&self.path)?;
            m.extend(d.iter().filter_map(|k| Some((k.clone(), self.map.get(k)?.clone()))));
            let t: String = m.iter().map(|(k, v)| format!("{k}={v}\r\n")).collect();
            write_atomic(&self.path, t.as_bytes())
        })?;
        d.clear();
        Ok(())
    }
}
/// Hız ölçümü açık mı (BETTER_OLCUM).
pub fn measuring() -> bool {
    static M: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *M.get_or_init(|| std::env::var_os("BETTER_OLCUM").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_windows_keep_each_others_settings() {
        let p = std::env::temp_dir().join(format!("better-ayar-{}.ini", std::process::id()));
        std::fs::write(&p, "ses=50\r\ntema=0\r\n").unwrap();
        let open = || Settings { path: p.clone(), map: Settings::read(&p).unwrap_or_default(), dirty: Default::default() };
        let (mut a, mut b) = (open(), open());
        a.set("tema", 2);
        a.save().unwrap();
        b.set("ses", 80);
        b.save().unwrap();
        a.set("eq", 1);
        a.save().unwrap();
        let c = open();
        assert_eq!((c.get("tema"), c.get("ses"), c.get("eq")), (Some("2"), Some("80"), Some("1")));
        // Dosya o an okunamıyorsa ayarlar boş sayılıp ezilmez; değişiklik kaybolmaz, sonraki kayıtta yazılır.
        b.set("tema", 1);
        crate::guvenli::unreadable(&p, || assert!(b.save().is_err()));
        assert_eq!((open().get("tema"), open().get("ses"), open().get("eq")), (Some("2"), Some("80"), Some("1")));
        b.save().unwrap();
        assert_eq!((open().get("tema"), open().get("ses"), open().get("eq")), (Some("1"), Some("80"), Some("1")));
        std::fs::remove_file(p).unwrap();
    }
}
