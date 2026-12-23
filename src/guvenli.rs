//! Güvenli dosya yazma: hiçbir hata özgün dosyanın son kopyasını götürmemeli.
use crate::trf;
use crate::util::{ext_of, file_name, pcw, wide, wpath};
use std::cell::Cell;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;

/// Yazılmakta olan geçici dosya; değişken düşünce silinir (yerine konduysa zaten yoktur).
pub struct Temp(pub PathBuf);
static LIVE: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
impl Temp {
    /// Hedefin yanında, uzantısı aynı ve başka pencerelerle çakışmayan bir ad.
    pub fn beside(dst: &Path) -> Temp {
        static N: AtomicU64 = AtomicU64::new(0);
        let (n, e) = (N.fetch_add(1, Ordering::Relaxed), ext_of(dst));
        let t = dst.with_file_name(format!(".{}.{}-{n}.better-tmp{}{e}", file_name(dst), std::process::id(), if e.is_empty() { "" } else { "." }));
        LIVE.lock().unwrap().push(t.clone());
        Temp(t)
    }
    /// Kurtarma için dosyayı diskte bırakır.
    fn keep(self) {
        LIVE.lock().unwrap().retain(|p| *p != self.0);
        std::mem::forget(self);
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        LIVE.lock().unwrap().retain(|p| *p != self.0);
    }
}
/// Hazır geçici dosyayı hedefin yerine koyar. İzinler ve oluşturulma tarihi korunur.
pub fn swap(tmp: Temp, dst: &Path) -> io::Result<()> {
    #[cfg(test)]
    if let Some(f) = FAULT.with(|f| f.take()) {
        return swap_with(tmp, dst, f);
    }
    swap_with(tmp, dst, replace)
}
#[cfg(test)]
type Fault = fn(&Path, &Path, &Path) -> io::Result<()>;
#[cfg(test)]
thread_local! {
    /// Sınama: sıradaki yer değiştirme bu hatayla sonuçlanır.
    static FAULT: std::cell::Cell<Option<Fault>> = const { std::cell::Cell::new(None) };
}
fn os(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xffff)
}
fn replace(dst: &Path, tmp: &Path, bak: &Path) -> io::Result<()> {
    unsafe { ReplaceFileW(pcw(&wpath(dst)), pcw(&wpath(tmp)), pcw(&wpath(bak)), REPLACE_FILE_FLAGS(0), None, None).map_err(os) }
}
fn swap_with(tmp: Temp, dst: &Path, op: impl Fn(&Path, &Path, &Path) -> io::Result<()>) -> io::Result<()> {
    if !dst.exists() {
        return std::fs::rename(&tmp.0, dst);
    }
    let bak = dst.with_file_name(format!(".{}.{}.better-yedek", file_name(dst), std::process::id()));
    let mut n = 0;
    loop {
        let Err(e) = op(dst, &tmp.0, &bak) else {
            let _ = std::fs::remove_file(&bak);
            return Ok(());
        };
        if !dst.exists() {
            // Yer değiştirme yarıda kaldı: önce özgün dosya geri alınır, o da yoksa yeni sürüm yerine konur.
            if bak.exists() {
                if std::fs::rename(&bak, dst).is_err() {
                    let (b, t) = (bak.display().to_string(), tmp.0.display().to_string());
                    tmp.keep();
                    return Err(io::Error::other(trf!("dosya yerine konamadı; özgün hâli \"{b}\", yeni hâli \"{t}\" adıyla duruyor", "the file couldn't be put in place; the original remains as \"{b}\" and the new version as \"{t}\"")));
                }
            } else {
                return match std::fs::rename(&tmp.0, dst) {
                    Ok(()) => Ok(()),
                    Err(_) => {
                        let t = tmp.0.display().to_string();
                        tmp.keep();
                        Err(io::Error::other(trf!("dosya yerine konamadı; \"{t}\" adıyla duruyor", "the file couldn't be put in place; it remains as \"{t}\"")))
                    }
                };
            }
        }
        // Virüs tarayıcısı ya da dizin oluşturucu dosyayı bir an tutabilir.
        let busy = matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1175));
        if n == 5 || !busy {
            // Bazı ağ diskleri yer değiştirmeyi hiç desteklemez: aynı işi iki adımda yapar.
            return if matches!(e.raw_os_error(), Some(1 | 50 | 87 | 120)) { by_rename(&tmp.0, dst, &bak) } else { Err(e) };
        }
        n += 1;
        std::thread::sleep(std::time::Duration::from_millis(60 * n));
    }
}
fn by_rename(tmp: &Path, dst: &Path, bak: &Path) -> io::Result<()> {
    std::fs::rename(dst, bak)?;
    if let Err(e) = std::fs::rename(tmp, dst) {
        std::fs::rename(bak, dst)?;
        return Err(e);
    }
    let _ = std::fs::remove_file(bak);
    Ok(())
}
/// Yarım kalan yazmalar özgün dosyayı bozmasın diye önce geçici dosyaya yazar.
pub fn write_atomic(dst: &Path, data: &[u8]) -> io::Result<()> {
    swap(filled(dst, data)?, dst)
}
fn filled(dst: &Path, data: &[u8]) -> io::Result<Temp> {
    use std::io::Write;
    let tmp = Temp::beside(dst);
    let mut f = std::fs::File::create(&tmp.0)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(tmp)
}
/// Aynı diskte taşır; hedef doluysa hata verir (`std::fs::rename` üzerine yazardı).
pub fn shift(from: &Path, to: &Path) -> io::Result<()> {
    unsafe { MoveFileExW(pcw(&wpath(from)), pcw(&wpath(to)), MOVE_FILE_FLAGS(0)).map_err(os) }
}
/// Hedef adı dolu olduğu için başarısız olan işlem.
pub fn taken(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(80 | 183))
}
/// Bir çıktının nereye konacağı. İş sürerken ad dolarsa kimsenin dosyası ezilmez.
#[derive(Clone, Debug)]
pub enum Out {
    /// Kaydetme penceresinde değiştirilmesi onaylanan dosya.
    Replace(PathBuf),
    /// `klasör/ad.uz`; doluysa `ad 2.uz`, `ad 3.uz`…
    New { stem: PathBuf, ext: String },
}
impl Out {
    /// Kaydetme penceresinden gelen yol: o an var olan dosyayı değiştirmeyi kullanıcı onaylamıştır.
    pub fn at(dst: &Path) -> Out {
        if dst.exists() { Out::Replace(dst.into()) } else { Out::New { stem: dst.with_extension(""), ext: ext_raw(dst) } }
    }
    /// `p` dosyasının yanında `ad-ek.uzantı`.
    pub fn beside(p: &Path, suffix: &str, ext: &str) -> Out {
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Out::New { stem: p.with_file_name(format!("{stem}{suffix}")), ext: ext.into() }
    }
    fn name(&self, n: u32) -> PathBuf {
        match self {
            Out::Replace(p) => p.clone(),
            Out::New { stem, ext } => {
                let (no, dot) = (if n < 2 { String::new() } else { format!(" {n}") }, if ext.is_empty() { "" } else { "." });
                stem.with_file_name(format!("{}{no}{dot}{ext}", file_name(stem)))
            }
        }
    }
    pub fn temp(&self) -> Temp {
        Temp::beside(&self.name(1))
    }
    /// Hazır dosyayı yerine koyar ve aldığı adı döndürür.
    pub fn put(&self, tmp: Temp) -> io::Result<PathBuf> {
        if let Out::Replace(p) = self {
            return swap(tmp, p).map(|_| p.clone());
        }
        let (mut n, mut busy) = (1, 0);
        loop {
            let p = self.name(n);
            if p.exists() {
                n += 1;
                continue;
            }
            match shift(&tmp.0, &p) {
                Ok(()) => return Ok(p),
                Err(e) if taken(&e) && n < 100_000 => n += 1,
                // Virüs tarayıcısı yeni yazılan dosyayı bir an tutabilir.
                Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) && busy < 5 => {
                    busy += 1;
                    std::thread::sleep(std::time::Duration::from_millis(60 * busy));
                }
                Err(e) => return Err(e),
            }
        }
    }
    /// Boş bir dosya açarak adı ayırır; içeriği sonradan başka bir iş yazar.
    pub fn reserve(&self) -> io::Result<PathBuf> {
        let mut n = 1;
        loop {
            let p = self.name(n);
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => return Ok(p),
                Err(e) if taken(&e) => n += 1,
                Err(e) => return Err(e),
            }
        }
    }
    pub fn write(&self, data: &[u8]) -> io::Result<PathBuf> {
        self.put(filled(&self.name(1), data)?)
    }
}
fn ext_raw(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()
}
/// Metin dosyasını okur. Yalnızca bulunamayan dosya boş sayılır: okunamayan bir kaydın üstüne boşmuş gibi yazılamaz.
pub fn read_text(p: &Path) -> io::Result<String> {
    let mut n = 0;
    loop {
        match std::fs::read(p) {
            // Bozuk bir bayt yüzünden kaydın geri kalanı atılmaz.
            Ok(b) => return Ok(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) if n == 4 || !matches!(e.raw_os_error(), Some(5 | 32 | 33)) => return Err(e),
            Err(_) => {
                n += 1;
                std::thread::sleep(std::time::Duration::from_millis(20 * n));
            }
        }
    }
}

/// İki yol aynı dosyayı mı gösteriyor: birim ve dosya kimliğine bakar (harf büyüklüğü, kısa ad, sabit bağ fark etmez).
pub fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| unsafe {
        let h = CreateFileW(pcw(&wpath(p)), 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?;
        let mut i = BY_HANDLE_FILE_INFORMATION::default();
        let r = GetFileInformationByHandle(h, &mut i);
        let _ = CloseHandle(h);
        r.ok()?;
        Some((i.dwVolumeSerialNumber, i.nFileIndexHigh, i.nFileIndexLow))
    };
    match (id(a), id(b)) {
        (Some(x), Some(y)) if x != (0, 0, 0) => x == y,
        _ => {
            let n = |p: &Path| std::path::absolute(p).unwrap_or(p.into()).to_string_lossy().to_lowercase();
            n(a) == n(b)
        }
    }
}

/// Aynı dosyayı kullanan Better pencereleri sırayla yazsın diye adlı kilit altında çalıştırır.
pub fn locked<T>(name: &str, f: impl FnOnce() -> T) -> T {
    unsafe {
        let h = CreateMutexW(None, false, pcw(&wide(&format!("Local\\Better-{name}")))).ok();
        // Kilidi tutan pencere çökerse (WAIT_ABANDONED) kilit yine bize geçer.
        let own = h.is_some_and(|h| matches!(WaitForSingleObject(h, 3000), WAIT_OBJECT_0 | WAIT_ABANDONED));
        let r = f();
        if let Some(h) = h {
            if own {
                let _ = ReleaseMutex(h);
            }
            let _ = CloseHandle(h);
        }
        r
    }
}

// ---------------------------------------------------------------- iş iptali
static STOP: AtomicBool = AtomicBool::new(false);
static GONE: Mutex<Option<HashSet<u64>>> = Mutex::new(None);
thread_local!(static JOB: Cell<u64> = const { Cell::new(0) });
static ACTIVE: AtomicU64 = AtomicU64::new(0);
/// Bu iş parçacığının hangi işi yürüttüğünü bildirir.
pub fn enter(id: u64) {
    ACTIVE.fetch_add(1, Ordering::SeqCst);
    JOB.with(|j| j.set(id));
}
pub fn leave() {
    ACTIVE.fetch_sub(1, Ordering::SeqCst);
}
/// Kapanış: süren işleri durdurur, kısa süre bekler ve geçici dosyaları temizler.
pub fn finish() {
    STOP.store(true, Ordering::SeqCst);
    let t = std::time::Instant::now();
    while ACTIVE.load(Ordering::SeqCst) > 0 && t.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for p in LIVE.lock().unwrap().drain(..) {
        let _ = std::fs::remove_file(p);
    }
}
pub fn cancel(id: u64) {
    GONE.lock().unwrap().get_or_insert_with(HashSet::new).insert(id);
}
/// Yürüyen iş durdurulmak istendi mi?
pub fn stopped() -> bool {
    STOP.load(Ordering::Relaxed) || JOB.with(|j| j.get()) != 0 && GONE.lock().unwrap().as_ref().is_some_and(|g| g.contains(&JOB.with(|j| j.get())))
}
pub const STOPPED: &str = "İşlem durduruldu, yarım dosya bırakılmadı";

/// Süreci bekletmeden bitirir. `exit` bütün DLL'lerin kapanış kodunu çalıştırır; ekran sürücüsü ya da
/// video motoru orada takılırsa pencere kapanır ama program arkada kalır. Kaydedilecek her şey bundan önce yazılmıştır.
pub fn quit(code: i32) -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code as u32);
    }
    std::process::exit(code)
}

/// Sınama: dosyayı `f` başlarken kimse okuyamaz, kısa süre sonra bırakır. Yazmaların yeniden denemesi bu arada başarılı olur;
/// okuma hatasını boş sayan kod eski içeriği böyle siler.
#[cfg(test)]
pub fn unreadable(p: &Path, f: impl FnOnce()) {
    use std::os::windows::fs::OpenOptionsExt;
    let h = std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(450));
        drop(h);
    });
    f();
    t.join().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("better-guvenli-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn setup(n: &str) -> (PathBuf, Temp) {
        let dst = dir(n).join("özgün.jpg");
        std::fs::write(&dst, "eski").unwrap();
        let t = Temp::beside(&dst);
        std::fs::write(&t.0, "yeni").unwrap();
        (dst, t)
    }
    fn fail(n: i32) -> io::Result<()> {
        Err(io::Error::from_raw_os_error(n))
    }
    fn files(dst: &Path) -> Vec<String> {
        std::fs::read_dir(dst.parent().unwrap()).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect()
    }
    /// Hata ne zaman gelirse gelsin hedef adında tam bir sürüm durmalı, artık kalmamalı.
    #[test]
    fn failures_never_lose_the_file() {
        // Kaydetmenin kullandığı iki yol da sınanır: ayar dosyası ve kaydetme penceresinde seçilen hedef.
        type Save = fn(&Path) -> io::Result<()>;
        let ways: [Save; 2] = [|d| write_atomic(d, b"yeni"), |d| Out::at(d).write(b"yeni").map(|_| ())];
        let cases: [(&str, Fault, bool, &str); 4] = [
            // 1175: hiçbir şey değişmedi
            ("a", |_, _, _| fail(1175), false, "eski"),
            // 1177: özgün dosya yedek adına alındı, yenisi yerine konamadı
            ("b", |d, _, b| { std::fs::rename(d, b).unwrap(); fail(1177) }, false, "eski"),
            // 1176: özgün dosya ortada yok; elde kalan tek kopya geçici dosya
            ("c", |d, _, _| { std::fs::remove_file(d).unwrap(); fail(1176) }, true, "yeni"),
            // Yer değiştirmeyi desteklemeyen disk
            ("d", |_, _, _| fail(50), true, "yeni"),
        ];
        for (n, fault, good, text) in cases {
            for save in ways {
                let (d, t) = setup(n);
                drop(t);
                FAULT.with(|f| f.set(Some(fault)));
                assert_eq!(save(&d).is_ok(), good, "{n}");
                assert!(FAULT.with(|f| f.take()).is_none(), "{n}: kaydetme güvenli yoldan geçmedi");
                assert_eq!((std::fs::read_to_string(&d).unwrap().as_str(), files(&d).len()), (text, 1), "{n}");
            }
        }
    }
    #[test]
    fn success_and_real_lock() {
        use std::os::windows::fs::OpenOptionsExt;
        let (d, t) = setup("e");
        swap(t, &d).unwrap();
        assert_eq!((std::fs::read_to_string(&d).unwrap().as_str(), files(&d).len()), ("yeni", 1));
        // Başka program dosyayı paylaşımsız tutuyor
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(&d).unwrap();
        assert!(write_atomic(&d, b"daha yeni").is_err());
        drop(hold);
        assert_eq!((std::fs::read_to_string(&d).unwrap().as_str(), files(&d).len()), ("yeni", 1));
    }
    /// Aynı adı aynı anda isteyen işlerin hiçbiri ötekini ezmemeli.
    #[test]
    fn overlapping_outputs_keep_everything() {
        let d = dir("yaris").join("foto.jpg");
        std::fs::write(&d, "özgün").unwrap();
        let out = Out::beside(&d, "-küçük", "jpg");
        let v: Vec<PathBuf> = (0..8)
            .map(|k| {
                let o = out.clone();
                std::thread::spawn(move || (0..12).map(|i| o.write(format!("{k}/{i}").as_bytes()).unwrap()).collect::<Vec<_>>())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect();
        let mut texts: Vec<String> = v.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        texts.sort();
        texts.dedup();
        assert_eq!((texts.len(), files(&d).len()), (96, 97));
        assert!(v.iter().any(|p| file_name(p) == "foto-küçük.jpg") && v.iter().any(|p| file_name(p) == "foto-küçük 96.jpg"));
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
    #[test]
    fn chosen_name_is_replaced_only_if_it_existed() {
        let d = dir("secim").join("a.b.PNG");
        let new = Out::at(&d);
        std::fs::write(&d, "sonradan geldi").unwrap();
        let p = new.write(b"yeni").unwrap();
        assert_eq!((file_name(&p).as_str(), std::fs::read_to_string(&d).unwrap().as_str()), ("a.b 2.PNG", "sonradan geldi"));
        assert_eq!(Out::at(&d).write(b"onaylandi").unwrap(), d);
        assert_eq!((std::fs::read_to_string(&d).unwrap().as_str(), files(&d).len()), ("onaylandi", 2));
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
    #[test]
    fn same() {
        let (d, t) = setup("f");
        let link = d.with_file_name("bag.jpg");
        let _ = std::fs::hard_link(&d, &link);
        assert!(same_file(&d, &PathBuf::from(d.to_string_lossy().to_uppercase())) && same_file(&d, &link) && !same_file(&d, &t.0));
        assert!(same_file(&d, &d.parent().unwrap().join(".").join("ÖZGÜN.JPG")));
        std::fs::remove_file(link).unwrap();
    }
    #[test]
    fn jobs() {
        std::thread::spawn(|| {
            enter(77);
            assert!(!stopped());
            cancel(77);
            assert!(stopped());
            leave();
        })
        .join()
        .unwrap();
        assert!(!stopped());
    }
}
