//! Küçük yardımcılar: metin, biçimleme, zaman, ayar dosyası.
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
        return format!("{b} bayt");
    } else if b < 1 << 20 {
        (f / 1024.0, "KB")
    } else if b < 1 << 30 {
        (f / 1048576.0, "MB")
    } else {
        (f / 1073741824.0, "GB")
    };
    let s = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", s.replace('.', ","))
}
/// Saniyeyi 1:02:03 biçiminde yazar.
pub fn fmt_time(t: f64) -> String {
    let t = if t.is_finite() { t.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
pub fn fmt_num(v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', ",")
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

/// Yarım kalan yazmalar özgün dosyayı bozmasın diye önce geçici dosyaya yazar.
pub fn write_atomic(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    use windows::Win32::Storage::FileSystem::*;
    let tmp = dst.with_file_name(format!(".{}.better-tmp", file_name(dst)));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    let r = if dst.exists() {
        unsafe {
            ReplaceFileW(pcw(&wpath(dst)), pcw(&wpath(&tmp)), None, REPLACE_FILE_FLAGS(0), None, None)
                .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xffff))
        }
    } else {
        std::fs::rename(&tmp, dst)
    };
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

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
    format!("{} {} {} {:02}:{:02}", b.wDay, AY[(b.wMonth.clamp(1, 12) - 1) as usize], b.wYear, b.wHour, b.wMinute)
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
        let mut map = std::collections::BTreeMap::new();
        if let Ok(t) = std::fs::read_to_string(&path) {
            for l in t.lines() {
                if let Some((k, v)) = l.split_once('=') {
                    map.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        Self { path, map }
    }
    pub fn num(&self, k: &str, d: f64) -> f64 {
        self.map.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.map.insert(k.into(), v.to_string());
    }
    pub fn save(&self) {
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let t: String = self.map.iter().map(|(k, v)| format!("{k}={v}\r\n")).collect();
        let _ = std::fs::write(&self.path, t);
    }
}
