//! Dosya işlemleri: çöp kutusu, geri alma, yeniden adlandırma, taşıma ve kopyalama.
//! Hiçbiri var olan bir dosyanın üzerine yazmaz.
use crate::dil::tr;
use crate::trf;
use crate::guvenli::{same_file, shift, stopped, taken, Temp, STOPPED};
use crate::formats::{kind_of, Kind};
use crate::util::{ext_of, file_name, pcw, wpath};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::core::{implement, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

type Bin = Rc<RefCell<Vec<(PathBuf, PathBuf)>>>;
/// Silinen her dosyanın çöp kutusundaki yerini not eder; geri alma bununla çalışır.
#[implement(IFileOperationProgressSink)]
struct Watch(Bin);
fn name(i: Option<&IShellItem>) -> Option<PathBuf> {
    unsafe {
        let p = i?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}
type R = windows::core::Result<()>;
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn StartOperations(&self) -> R { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> R { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> R { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> R { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> R { Ok(()) }
    fn PreDeleteItem(&self, _: u32, _: Option<&IShellItem>) -> R { Ok(()) }
    fn PostDeleteItem(&self, _: u32, i: Option<&IShellItem>, hr: HRESULT, new: Option<&IShellItem>) -> R {
        if let (true, Some(a), Some(b)) = (hr.is_ok(), name(i), name(new)) {
            self.0.borrow_mut().push((a, b));
        }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Option<&IShellItem>) -> R { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> R { Ok(()) }
    fn ResetTimer(&self) -> R { Ok(()) }
    fn PauseTimer(&self) -> R { Ok(()) }
    fn ResumeTimer(&self) -> R { Ok(()) }
}
/// Çöp kutusuna taşır. Çöp kutusu olmayan sürücülerde Windows kalıcı silme uyarısı gösterir.
/// Gerçekten giden dosyaları, biliniyorsa çöp kutusundaki yerleriyle döndürür.
pub fn recycle(hwnd: HWND, v: &[PathBuf]) -> Vec<(PathBuf, Option<PathBuf>)> {
    let bin: Bin = Default::default();
    let run = || -> windows::core::Result<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOwnerWindow(hwnd)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT)?;
            let w: IFileOperationProgressSink = Watch(bin.clone()).into();
            let ck = op.Advise(&w)?;
            for p in v {
                if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(pcw(&wpath(p)), None) {
                    op.DeleteItem(&i, None)?;
                }
            }
            let r = op.PerformOperations();
            let _ = op.Unadvise(ck);
            r
        }
    };
    let _ = run();
    let b = bin.borrow();
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    v.iter().filter(|p| !p.exists()).map(|p| (p.clone(), b.iter().find(|x| key(&x.0) == key(p)).map(|x| x.1.clone()))).collect()
}
/// `klasör/ad.uz` doluysa `ad (2).uz`, `ad (3).uz`…
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}
pub fn why(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(2 | 3) => tr("dosya artık yerinde değil", "the file is no longer there").into(),
        Some(5) => tr("yazma izni yok ya da dosya korumalı", "no write permission, or the file is protected").into(),
        Some(19) => tr("disk yazmaya karşı korumalı", "the disk is write-protected").into(),
        Some(32 | 33) => tr("başka bir program dosyayı kullanıyor", "another program is using the file").into(),
        Some(39 | 112) => tr("diskte yer kalmadı", "the disk is full").into(),
        Some(80 | 183) => tr("aynı adda bir dosya var", "a file with the same name exists").into(),
        Some(1235) => STOPPED.into(),
        _ => e.to_string(),
    }
}
/// Uzantısız yeni adı denetler; sorun varsa kullanıcıya gösterilecek açıklama döner.
pub fn check_name(s: &str) -> Result<(), String> {
    let up = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let port = |p: &str| up.strip_prefix(p).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"));
    Err(if s.trim().is_empty() {
        tr("Bir ad yazın", "Type a name").into()
    } else if let Some(c) = s.chars().find(|c| "\\/:*?\"<>|".contains(*c) || c.is_control()) {
        trf!("Dosya adında {c} kullanılamaz", "{c} can't be used in a file name")
    } else if s.ends_with(['.', ' ']) || s.starts_with(' ') {
        tr("Ad boşlukla başlayamaz, nokta ya da boşlukla bitemez", "A name can't start with a space or end with a dot or space").into()
    } else if matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT") {
        trf!("{up} adını Windows kendine ayırıyor", "Windows reserves the name {up}")
    } else if s.encode_utf16().count() > 240 {
        tr("Ad çok uzun", "The name is too long").into()
    } else {
        return Ok(());
    })
}
pub fn rename(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    // Yalnızca büyük/küçük harf değişiyorsa hedef zaten dosyanın kendisidir.
    if to.exists() && !same_file(from, to) {
        return Err(trf!("{} adında bir dosya zaten var", "A file named {} already exists", file_name(to)));
    }
    shift(from, to).map_err(|e| trf!("Ad değiştirilemedi: {}", "Couldn't rename: {}", why(&e)))
}
/// Kopyalamanın ilerleme bildirimi ve durdurulup durdurulmadığı.
type Copying<'a> = (&'a dyn Fn(f32), fn() -> bool);
unsafe extern "system" fn tick(all: i64, done: i64, _: i64, _: i64, _: u32, _: LPPROGRESS_ROUTINE_CALLBACK_REASON, _: HANDLE, _: HANDLE, d: *const core::ffi::c_void) -> u32 {
    let (f, stop) = &*(d as *const Copying);
    f(if all > 0 { done as f32 / all as f32 } else { 0.0 });
    stop() as u32
}
/// Kopya önce geçici adla yazılır: yarıda kesilirse hedefte bozuk dosya kalmaz.
fn copy_to(from: &Path, dst: &Path, prog: &dyn Fn(f32), stop: fn() -> bool) -> io::Result<Temp> {
    let t = Temp::beside(dst);
    let w: Copying = (prog, stop);
    unsafe {
        CopyFileExW(pcw(&wpath(from)), pcw(&wpath(&t.0)), Some(tick), Some(&w as *const Copying as *const _), None, 0).map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
    }
    if std::fs::metadata(from)?.len() != std::fs::metadata(&t.0)?.len() {
        return Err(io::Error::other(tr("kopya eksik kaldı", "the copy is incomplete")));
    }
    Ok(t)
}
/// Dosyayı klasöre taşır ya da kopyalar, yeni yerini döndürür. Ad doluysa numara ekler.
pub fn send(from: &Path, dir: &Path, mv: bool, prog: &dyn Fn(f32)) -> Result<PathBuf, String> {
    let bad = |e: io::Error| if e.raw_os_error() == Some(1235) { STOPPED.to_string() } else { format!("{} {}: {}", file_name(from), if mv { tr("taşınamadı", "couldn't be moved") } else { tr("kopyalanamadı", "couldn't be copied") }, why(&e)) };
    put(from, &|| free_name(dir, &file_name(from)), mv, prog, &DISK).map_err(bad)
}
/// Sınamada başka diski ve silme hatasını taklit edebilmek için ayrı durur.
struct Disk {
    shift: fn(&Path, &Path) -> io::Result<()>,
    remove: fn(&Path) -> io::Result<()>,
    there: fn(&Path) -> io::Result<bool>,
    stop: fn() -> bool,
}
const DISK: Disk = Disk { shift, remove: |p| std::fs::remove_file(p), there: |p| p.try_exists(), stop: stopped };
/// Kopyanın diske gerçekten yazılmasını bekler.
fn settle(p: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(p).and_then(|f| f.sync_all()).or_else(|e| if e.raw_os_error() == Some(5) { Ok(()) } else { Err(e) })
}
/// `next` her sorulduğunda o an boş olan bir ad verir; ad araya giren bir işe kaptırılırsa yeniden sorulur.
fn put(from: &Path, next: &dyn Fn() -> PathBuf, mv: bool, prog: &dyn Fn(f32), disk: &Disk) -> io::Result<PathBuf> {
    let place = |src: &Path, op: fn(&Path, &Path) -> io::Result<()>| {
        let mut dst = next();
        loop {
            match op(src, &dst) {
                Ok(()) => return Ok(dst),
                Err(e) if taken(&e) => match next() {
                    d if d != dst => dst = d,
                    _ => return Err(e),
                },
                Err(e) => return Err(e),
            }
        }
    };
    if mv {
        match place(from, disk.shift) {
            Err(e) if e.raw_os_error() == Some(17) => {} // başka disk: kopyala, sonra kaynağı sil
            r => return r,
        }
    }
    let t = copy_to(from, &next(), prog, disk.stop)?;
    let dst = place(&t.0, shift)?;
    if mv {
        // Kaynak ancak kopya diske gerçekten yazıldıktan sonra silinir.
        settle(&dst)?;
        if let Err(e) = (disk.remove)(from) {
            // Ağ paylaşımı silip yine de hata bildirebilir: kaynak yerinde değilse tek nüsha yeni kopyadır.
            match (disk.there)(from) {
                Ok(true) => {
                    let _ = std::fs::remove_file(&dst);
                    return Err(e);
                }
                Ok(false) => {}
                Err(_) => return Err(io::Error::other(trf!("kaynağa ulaşılamıyor; yeni kopya \"{}\" adıyla duruyor", "the source can't be reached; the new copy remains as \"{}\"", dst.display()))),
            }
        }
    }
    Ok(dst)
}

// ---------------------------------------------------------------- eş dosyalar
/// Fotoğrafları, onlarla birlikte gitmesi gereken dosyalarla öbekler: düzenleme kayıtları (.xmp, .aae) ve RAW+JPEG çiftinin
/// öteki yarısı. Her öbeğin ilk üyesi seçilen dosyadır.
pub fn groups(v: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    let part = |s: Option<&std::ffi::OsStr>| low(Path::new(s.unwrap_or_default()));
    let photo = |p: &Path| kind_of(p).is_image() && !kind_of(p).paged();
    let raw = |p: &Path| kind_of(p) == Kind::Raw;
    let shot = |p: &Path| matches!(ext_of(p).as_str(), "jpg" | "jpeg" | "jpe" | "heic" | "heif" | "hif");
    let side = |p: &Path| matches!(ext_of(p).as_str(), "xmp" | "aae");
    // Klasör bir kez okunur: gövde adı → fotoğraflar ve kayıtlar.
    let mut dirs: HashMap<PathBuf, HashMap<String, Vec<PathBuf>>> = HashMap::new();
    let (mut used, picked): (HashSet<String>, HashSet<String>) = (HashSet::new(), v.iter().map(|p| low(p)).collect());
    let mut out = vec![];
    for p in v {
        if !used.insert(low(p)) {
            continue;
        }
        let mut g = vec![p.clone()];
        if let (true, Some(d)) = (photo(p), p.parent()) {
            let all = dirs.entry(d.into()).or_insert_with(|| {
                let mut m: HashMap<String, Vec<PathBuf>> = HashMap::new();
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    let q = e.path();
                    if (side(&q) || photo(&q)) && e.file_type().is_ok_and(|t| t.is_file()) {
                        m.entry(part(q.file_stem())).or_default().push(q);
                    }
                }
                m
            });
            let none = vec![];
            let same = all.get(&part(p.file_stem())).unwrap_or(&none);
            let pair = |q: &Path| raw(p) && shot(q) || shot(p) && raw(q);
            g.extend(same.iter().filter(|q| pair(q) && !used.contains(&low(q))).cloned());
            // Aynı adlı başka bir fotoğraf yerinde kalıyorsa ortak kayıt da onunla kalır.
            let stays = same.iter().any(|q| photo(q) && !g.contains(q) && !picked.contains(&low(q)) && !used.contains(&low(q)));
            let mut more: Vec<PathBuf> = if stays { vec![] } else { same.iter().filter(|q| side(q)).cloned().collect() };
            for m in &g {
                more.extend(all.get(&part(m.file_name())).unwrap_or(&none).iter().filter(|q| side(q)).cloned());
            }
            more.retain(|q| !used.contains(&low(q)));
            g.extend(more);
            used.extend(g.iter().map(|q| low(q)));
        }
        out.push(g);
    }
    out
}
/// Öbeğin yeni yerleri: ortak gövde değişir, geri kalan ad (`.CR2`, `.CR2.xmp`) korunur.
fn moved_names(g: &[PathBuf], dir: &Path, stem: &str) -> Vec<PathBuf> {
    let n = g[0].file_stem().unwrap_or_default().to_string_lossy().chars().count();
    g.iter().map(|p| dir.join(format!("{stem}{}", file_name(p).chars().skip(n).collect::<String>()))).collect()
}
type Moves = Vec<(PathBuf, PathBuf)>;
/// Yapılamayan öbek işi: nedeni ve bütün çabaya karşın yeni yerinde kalan dosyalar.
pub type Broken = (String, Moves);
fn broken(why: String, left: Moves) -> Broken {
    if left.is_empty() {
        return (why, left);
    }
    let why = if why == STOPPED { tr("İşlem durduruldu", "The task was stopped").to_string() } else { why };
    let at = left.iter().map(|m| m.1.display().to_string()).collect::<Vec<_>>().join(", ");
    // Bildirim tek satırdır: yol başta durur ki kırpılmasın.
    (trf!("Eski yerine dönemedi: {at}. {why}", "Couldn't be moved back: {at}. {why}"), left)
}
/// Öbeğin bir üyesi taşınamazsa taşınanlar eski yerine döner; çift bölünmez. İş durdurulmuş olsa da
/// sonuna kadar yapılır. Dönemeyenleri verir.
fn put_back(done: &[(PathBuf, PathBuf)], disk: &Disk) -> Moves {
    let disk = Disk { stop: || false, ..*disk };
    let stuck = |(a, b): &&(PathBuf, PathBuf)| put(b, &|| a.clone(), true, &|_| {}, &disk).is_err() && (b.exists() || !a.exists());
    done.iter().filter(stuck).cloned().collect()
}
/// `send` gibi, ama öbeği hep birlikte ve aynı numarayla taşır.
pub fn send_group(g: &[PathBuf], dir: &Path, mv: bool, prog: &dyn Fn(f32)) -> Result<Moves, Broken> {
    if g.len() == 1 {
        return send(&g[0], dir, mv, prog).map(|to| vec![(g[0].clone(), to)]).map_err(|e| (e, vec![]));
    }
    group_on(g, dir, mv, prog, &DISK)
}
/// Başka sürücüye giderken önce bütün üyeler kopyalanır; kaynaklar ancak kopyaların hepsi güvendeyse silinir.
fn group_on(g: &[PathBuf], dir: &Path, mv: bool, prog: &dyn Fn(f32), disk: &Disk) -> Result<Moves, Broken> {
    let why = |a: &Path, e: &io::Error| if e.raw_os_error() == Some(1235) { STOPPED.into() } else { trf!("{} taşınamadı: {}", "{} couldn't be moved: {}", file_name(a), why(e)) };
    let stem = g[0].file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (mut temps, mut across): (Vec<Temp>, bool) = (vec![], !mv);
    'next: for n in 1.. {
        let to = moved_names(g, dir, &if n == 1 { stem.clone() } else { format!("{stem} ({n})") });
        if to.iter().any(|p| p.exists()) {
            continue;
        }
        let mut done: Moves = vec![];
        if !across {
            for (a, b) in g.iter().zip(&to) {
                if let Err(e) = (disk.shift)(a, b) {
                    let left = put_back(&done, disk);
                    match e.raw_os_error() {
                        _ if !left.is_empty() => {}
                        Some(17) => {
                            across = true;
                            break;
                        }
                        _ if taken(&e) => continue 'next,
                        _ => {}
                    }
                    return Err(broken(why(a, &e), left));
                }
                done.push((a.clone(), b.clone()));
            }
            if !across {
                return Ok(done);
            }
            done.clear();
        }
        if temps.is_empty() {
            for (k, (a, b)) in g.iter().zip(&to).enumerate() {
                temps.push(copy_to(a, b, &|f| prog((k as f32 + f) / g.len() as f32), disk.stop).map_err(|e| (why(a, &e), vec![]))?);
            }
        }
        for ((a, b), t) in g.iter().zip(&to).zip(&temps) {
            if let Err(e) = shift(&t.0, b) {
                // Konan kopyalar geçici adına döner: başka numarayla yeniden denenir ya da silinirler.
                let back = done.iter().zip(&temps).all(|(m, t)| shift(&m.1, &t.0).is_ok());
                if back && taken(&e) {
                    continue 'next;
                }
                drop_copies(&done);
                return Err((why(a, &e), vec![]));
            }
            done.push((a.clone(), b.clone()));
        }
        if !mv {
            return Ok(done);
        }
        let safe = done.iter().try_for_each(|m| settle(&m.1).map_err(|e| why(&m.0, &e)));
        if let Err(e) = safe.and_then(|_| if (disk.stop)() { Err(STOPPED.into()) } else { Ok(()) }) {
            drop_copies(&done);
            return Err((e, vec![]));
        }
        // Buradan sonra durdurulmaz: silme bir anda biter, yarıda kalırsa hepsi geri gelir.
        for (k, (a, _)) in done.iter().enumerate() {
            let Err(e) = (disk.remove)(a) else { continue };
            // Ağ paylaşımı silip yine de hata bildirebilir.
            let there = (disk.there)(a);
            if matches!(there, Ok(false)) {
                continue;
            }
            // Kaynağa ulaşılamıyorsa disk arızalı olabilir ve kopyalar son sağlam nüshadır: hiçbirine dokunulmaz.
            if there.is_err() {
                return Err(broken(why(a, &e), done));
            }
            drop_copies(&done[k..]);
            return Err(broken(why(a, &e), put_back(&done[..k], disk)));
        }
        return Ok(done);
    }
    unreachable!()
}
/// Kaynağı yerinde duran kopyaları siler.
fn drop_copies(v: &[(PathBuf, PathBuf)]) {
    for (_, b) in v {
        let _ = std::fs::remove_file(b);
    }
}
/// Yeni gövde adı öbeğin bütün üyeleri için boş mu?
pub fn free_for(g: &[PathBuf], stem: &str) -> bool {
    moved_names(g, g[0].parent().unwrap_or(Path::new(".")), stem).iter().zip(g).all(|(b, a)| a == b || !b.exists())
}
/// Öbeği yeniden adlandırır; ya hepsi ya hiçbiri.
pub fn rename_group(g: &[PathBuf], stem: &str) -> Result<Moves, Broken> {
    let to = moved_names(g, g[0].parent().unwrap_or(Path::new(".")), stem);
    if let Some((_, b)) = g.iter().zip(&to).find(|(a, b)| b.exists() && !same_file(a, b)) {
        return Err((trf!("{} adında bir dosya zaten var", "A file named {} already exists", file_name(b)), vec![]));
    }
    let mut done: Moves = vec![];
    for (a, b) in g.iter().zip(to) {
        if let Err(e) = rename(a, &b) {
            return Err(broken(e, put_back(&done, &DISK)));
        }
        if *a != b {
            done.push((a.clone(), b));
        }
    }
    Ok(done)
}

/// Zaten `dir` içinde olmayanlar. Klasör başka harf büyüklüğüyle ya da başka yoldan (bağlantı, eşlenmiş sürücü) seçilmiş olabilir.
pub fn outside(v: Vec<PathBuf>, dir: &Path) -> Vec<PathBuf> {
    let mut seen: HashMap<PathBuf, bool> = HashMap::new();
    v.into_iter().filter(|p| p.parent().is_none_or(|d| !*seen.entry(d.into()).or_insert_with(|| same_file(d, dir)))).collect()
}

/// Geri alınabilir tek adım.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Çöp kutusundan eski yerine.
    Restore { bin: PathBuf, to: PathBuf },
    /// Adı ya da yeri değişmiş dosyayı eskisine döndürür.
    Back { now: PathBuf, was: PathBuf },
    /// Oluşturulan kopyayı çöp kutusuna atar.
    Drop(PathBuf),
    Rate(PathBuf, u8),
    /// Albüm ya da etiketin içeriği; dosyaya dokunmaz.
    Shelf(crate::album::Key, crate::album::Put),
}
#[derive(Debug, Clone)]
pub struct Undo {
    pub what: String,
    pub steps: Vec<Step>,
}
/// Adımı uygular ve dosyanın yeni yerini döndürür. Dosyaya dokunmayan adımlar `None` verir.
pub fn revert(s: &Step, prog: &dyn Fn(f32)) -> Result<Option<PathBuf>, String> {
    match s {
        Step::Restore { bin, to } => {
            if !bin.exists() {
                return Err(trf!("{} çöp kutusunda artık yok", "{} is no longer in the Recycle Bin", file_name(to)));
            }
            let dir = to.parent().unwrap_or(Path::new("."));
            let _ = std::fs::create_dir_all(dir);
            let dst = put(bin, &|| free_name(dir, &file_name(to)), true, prog, &DISK).map_err(|e| trf!("{} geri getirilemedi: {}", "{} couldn't be restored: {}", file_name(to), why(&e)))?;
            // Windows her öğe için yanında bir de bilgi dosyası ($I…) tutar.
            if let Some(n) = file_name(bin).strip_prefix("$R") {
                let _ = std::fs::remove_file(bin.with_file_name(format!("$I{n}")));
            }
            Ok(Some(dst))
        }
        Step::Back { now, was } => {
            let dir = was.parent().unwrap_or(Path::new("."));
            let _ = std::fs::create_dir_all(dir);
            let next = || if was.exists() && !same_file(now, was) { free_name(dir, &file_name(was)) } else { was.clone() };
            let dst = put(now, &next, true, prog, &DISK).map_err(|e| trf!("{} geri alınamadı: {}", "{} couldn't be undone: {}", file_name(now), why(&e)))?;
            Ok(Some(dst))
        }
        Step::Drop(_) | Step::Rate(..) | Step::Shelf(..) => Ok(None),
    }
}

#[derive(Default)]
pub struct Undone {
    /// (bulunduğu yer, döndüğü yer)
    pub moved: Moves,
    /// Çöp kutusundan dönenler.
    pub back: Vec<PathBuf>,
    /// Yapılamayan ama yeniden denenebilecek adımlar.
    pub left: Vec<Step>,
    pub err: Option<String>,
}
/// Dosya adımlarını sırayla geri alır. Bir an kilitli duran dosyanın adımı kaybolmaz; kaynağı artık olmayan adım bırakılır.
pub fn revert_all(v: Vec<Step>, prog: &dyn Fn(f32)) -> Undone {
    let (mut u, n) = (Undone::default(), v.len() as f32);
    for (k, s) in v.into_iter().enumerate() {
        match (revert(&s, &|f| prog((k as f32 + f) / n)), &s) {
            (Ok(Some(to)), Step::Back { now, .. }) => u.moved.push((now.clone(), to)),
            (Ok(Some(to)), _) => u.back.push(to),
            (Ok(None), _) => {}
            (Err(e), _) => {
                u.err = Some(e);
                if matches!(&s, Step::Back { now: p, .. } | Step::Restore { bin: p, .. } if p.exists()) {
                    u.left.push(s);
                }
            }
        }
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("better-dosya-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("alt")).unwrap();
        d
    }
    fn rd(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }
    #[test]
    fn names() {
        for s in ["", " ", "a/b", "a:b", "soru?", "nokta.", "boşluk ", "CON", "com1", "LPT9.eski", "a\tb"] {
            assert!(check_name(s).is_err(), "{s:?}");
        }
        for s in ["Tatil 2026", "çğıöşü İ", "com10", "konsol", "a.b.c", ".gizli", "🙂"] {
            assert!(check_name(s).is_ok(), "{s:?}");
        }
    }
    #[test]
    fn nothing_is_overwritten() {
        let d = dir("ad");
        let (a, b) = (d.join("a.jpg"), d.join("b.jpg"));
        std::fs::write(&a, "A").unwrap();
        std::fs::write(&b, "B").unwrap();
        assert!(rename(&a, &b).is_err());
        assert_eq!((rd(&a), rd(&b)), ("A".into(), "B".into()));
        // Yalnızca harf büyüklüğü
        rename(&a, &d.join("A.JPG")).unwrap();
        assert!(std::fs::read_dir(&d).unwrap().flatten().any(|f| f.file_name() == "A.JPG"));
        // Aynı ad hedefte varsa numara alır
        std::fs::write(d.join("alt").join("b.jpg"), "eski").unwrap();
        let to = send(&b, &d.join("alt"), true, &|_| {}).unwrap();
        assert_eq!((file_name(&to), rd(&to), rd(&d.join("alt").join("b.jpg")), b.exists()), ("b (2).jpg".into(), "B".into(), "eski".into(), false));
        let c = send(&to, &d, false, &|_| {}).unwrap();
        assert_eq!((rd(&c), rd(&to), file_name(&c)), ("B".into(), "B".into(), "b (2).jpg".into()));
        // Geri alma, bu arada dolan eski adın üzerine yazmaz
        std::fs::write(&b, "sonradan").unwrap();
        let r = revert(&Step::Back { now: to, was: b.clone() }, &|_| {}).unwrap().unwrap();
        assert_eq!((rd(&b), rd(&r)), ("sonradan".into(), "B".into()));
        assert!(send(&d.join("yok.jpg"), &d, true, &|_| {}).unwrap_err().contains("yerinde değil"));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Başka diske taşımada kaynağı silmek hata verirse geriye hep en az bir tam dosya kalmalı.
    #[test]
    fn move_between_disks_never_loses_the_file() {
        const OTHER: fn(&Path, &Path) -> io::Result<()> = |_, _| Err(io::Error::from_raw_os_error(17));
        let d = dir("disk");
        let a = d.join("a.jpg");
        let go = |remove| {
            std::fs::write(&a, "A").unwrap();
            put(&a, &|| free_name(&d.join("alt"), "a.jpg"), true, &|_| {}, &Disk { shift: OTHER, remove, ..DISK })
        };
        // Silme hata verdi ve kaynak duruyor: yeni kopya geri alınır
        assert!(go(|_| Err(io::Error::from_raw_os_error(32))).is_err());
        assert_eq!((rd(&a), std::fs::read_dir(d.join("alt")).unwrap().count()), ("A".into(), 0));
        // Paylaşım dosyayı sildi ama hata bildirdi: kopya tek nüshadır, durmalı
        let to = go(|p| std::fs::remove_file(p).and(Err(io::Error::from_raw_os_error(64)))).unwrap();
        assert_eq!((rd(&to), a.exists()), ("A".into(), false));
        // Sorunsuz taşıma, dolu ad numara alır
        let to = go(|p| std::fs::remove_file(p)).unwrap();
        assert_eq!((rd(&to), file_name(&to), a.exists()), ("A".into(), "a (2).jpg".into(), false));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Başka sürücüye taşırken ikinci eş kopyalanırken durdurulursa çift bölünmez.
    #[test]
    fn a_stopped_move_keeps_the_pair_together() {
        let d = dir("cift");
        let g = [d.join("a.jpg"), d.join("a.cr2")];
        g.iter().for_each(|p| std::fs::write(p, vec![7u8; 4 << 20]).unwrap());
        let (g2, alt) = (g.clone(), d.join("alt"));
        let r = std::thread::spawn(move || {
            crate::guvenli::enter(992);
            let r = group_on(&g2, &alt, true, &|f| if f > 0.6 { crate::guvenli::cancel(992) }, &Disk { shift: |_, _| Err(io::Error::from_raw_os_error(17)), ..DISK });
            crate::guvenli::leave();
            r
        });
        assert_eq!(r.join().unwrap(), Err((STOPPED.into(), vec![])));
        assert_eq!((ls(&d), ls(&d.join("alt"))), (vec!["a.cr2".into(), "a.jpg".into()], vec![]));
        // Kopyalar tamamlandıktan sonra, kaynaklar silinmeden durdurma da hiçbir şeyi taşımaz.
        static TO: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        TO.set(d.join("alt").join("a.cr2")).unwrap();
        let late = Disk { shift: |_, _| Err(io::Error::from_raw_os_error(17)), stop: || TO.get().unwrap().exists(), ..DISK };
        assert_eq!(group_on(&g, &d.join("alt"), true, &|_| {}, &late), Err((STOPPED.into(), vec![])));
        assert_eq!((ls(&d).len(), ls(&d.join("alt")).len()), (2, 0));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Kaynaklardan biri silinemezse çift eski yerinde toplanır, o sırada iş durdurulmuş olsa bile. Dönemeyen bildirilir.
    #[test]
    fn a_pair_is_reunited_when_a_source_cannot_be_removed() {
        let d = dir("birlik");
        let g = [d.join("a.jpg"), d.join("a.cr2")];
        let go = |remove| {
            g.iter().for_each(|p| std::fs::write(p, file_name(p)).unwrap());
            let (g, alt) = (g.clone(), d.join("alt"));
            std::thread::spawn(move || {
                crate::guvenli::enter(993);
                let r = group_on(&g, &alt, true, &|_| {}, &Disk { shift: |_, _| Err(io::Error::from_raw_os_error(17)), remove, ..DISK });
                crate::guvenli::leave();
                r
            })
            .join()
            .unwrap()
        };
        let both = vec!["a.cr2".to_string(), "a.jpg".to_string()];
        // Sorunsuz taşıma
        assert_eq!(go(|p| std::fs::remove_file(p)).unwrap().len(), 2);
        assert_eq!((ls(&d), ls(&d.join("alt"))), (vec![], both.clone()));
        both.iter().for_each(|n| std::fs::remove_file(d.join("alt").join(n)).unwrap());
        // Geri konacak kaynak yerine başka dosya gelmiş: üstüne yazılmaz, taşınanın yeri söylenir
        let (e, left) = go(|p| if ext_of(p) == "jpg" { std::fs::remove_file(p).and_then(|_| std::fs::write(p, "başka")) } else { Err(io::Error::from_raw_os_error(32)) }).unwrap_err();
        let to = d.join("alt").join("a.jpg");
        assert_eq!((left, e.contains(&to.display().to_string())), (vec![(g[0].clone(), to.clone())], true));
        assert_eq!((rd(&to), rd(&g[0]), rd(&g[1]), ls(&d.join("alt")).len()), ("a.jpg".into(), "başka".into(), "a.cr2".into(), 1));
        std::fs::remove_file(to).unwrap();
        // JPEG silindi, RAW kilitli ve iş durduruldu: JPEG geri gelir
        let r = go(|p| if ext_of(p) == "jpg" { std::fs::remove_file(p) } else { crate::guvenli::cancel(993); Err(io::Error::from_raw_os_error(32)) });
        assert!(r.unwrap_err().1.is_empty());
        assert_eq!((ls(&d), ls(&d.join("alt")), rd(&g[0])), (both, vec![], "a.jpg".into()));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Silme sırasında disk ulaşılamaz olursa kopyalar son sağlam nüsha olabilir: hiçbiri silinmez, hepsinin yeri söylenir.
    #[test]
    fn an_unreachable_source_keeps_every_copy() {
        let d = dir("ariza");
        let g = [d.join("a.jpg"), d.join("a.cr2"), d.join("a.xmp")];
        g.iter().for_each(|p| std::fs::write(p, file_name(p)).unwrap());
        // İlk kaynak silinir, ikincide disk gider.
        let gone = Disk {
            shift: |_, _| Err(io::Error::from_raw_os_error(17)),
            remove: |p| if ext_of(p) == "jpg" { std::fs::remove_file(p) } else { Err(io::Error::from_raw_os_error(1117)) },
            there: |_| Err(io::Error::from_raw_os_error(1117)),
            ..DISK
        };
        let (e, left) = group_on(&g, &d.join("alt"), true, &|_| {}, &gone).unwrap_err();
        let to: Moves = g.iter().map(|p| (p.clone(), d.join("alt").join(file_name(p)))).collect();
        assert_eq!(ls(&d.join("alt")), ["a.cr2", "a.jpg", "a.xmp"]);
        assert!(to.iter().all(|(a, b)| rd(b) == file_name(a) && e.contains(&b.display().to_string())), "{e}");
        assert_eq!(left, to);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Klasörün başka yazılışı da aynı klasördür.
    #[test]
    fn the_same_folder_is_recognised() {
        let d = dir("harf");
        let v = vec![d.join("a.jpg"), d.join("alt").join("b.jpg")];
        for same in [d.clone(), d.to_string_lossy().to_uppercase().into(), d.join("alt").join("..")] {
            assert_eq!(outside(v.clone(), &same), v[1..]);
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Aynı adlı dosyalar aynı klasöre aynı anda gelirse her biri kendi adını alır.
    #[test]
    fn simultaneous_sends_all_arrive() {
        let d = dir("ayni");
        let v: Vec<PathBuf> = (0..24).map(|i| d.join(i.to_string()).join("foto.jpg")).collect();
        for p in &v {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, p.display().to_string()).unwrap();
        }
        let t: Vec<_> = v.chunks(6).map(|c| (c.to_vec(), d.join("alt"))).enumerate().map(|(i, (c, to))| std::thread::spawn(move || c.iter().map(|p| send(p, &to, i % 2 == 0, &|_| {}).unwrap()).collect::<Vec<_>>())).collect();
        let mut got: Vec<String> = t.into_iter().flat_map(|t| t.join().unwrap()).map(|p| rd(&p)).collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), 24);
        std::fs::remove_dir_all(d).unwrap();
    }
    fn ls(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    /// Başka programın tuttuğu dosya geri alınamadığında adım kaybolmaz, dosya serbest kalınca tamamlanır.
    #[test]
    fn a_failed_undo_can_be_retried() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("geri");
        let v: Vec<Step> = ["a", "b", "yok"].iter().map(|n| Step::Back { now: d.join("alt").join(n), was: d.join(n) }).collect();
        ["a", "b"].iter().for_each(|n| std::fs::write(d.join("alt").join(n), n).unwrap());
        let hold = std::fs::OpenOptions::new().read(true).share_mode(1).open(d.join("alt").join("b")).unwrap();
        let u = revert_all(v.clone(), &|_| {});
        assert!(u.err.is_some());
        assert_eq!((u.moved.len(), &u.left[..]), (1, &v[1..2]));
        drop(hold);
        let u = revert_all(u.left, &|_| {});
        assert_eq!((u.err, u.left.len(), ls(&d)), (None, 0, vec!["a".to_string(), "b".into()]));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Düzenleme kayıtları ve RAW eşi fotoğrafla gider; ilgisiz ya da ortak dosyalar yerinde kalır.
    #[test]
    fn companions_travel_with_the_photo() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("es");
        let all = ["IMG_1.JPG", "IMG_1.CR2", "IMG_1.xmp", "img_1.cr2.xmp", "IMG_1.AAE", "IMG_10.CR2", "tek.png", "tek.jpg", "tek.xmp", "IMG_1.txt"];
        all.iter().for_each(|n| std::fs::write(d.join(n), n).unwrap());
        let names = |g: &[PathBuf]| {
            let mut v: Vec<String> = g.iter().map(|p| file_name(p)).collect();
            v[1..].sort();
            v
        };
        let g = groups(&[d.join("IMG_1.JPG"), d.join("IMG_1.CR2"), d.join("tek.png")]);
        assert_eq!(g.len(), 2);
        assert_eq!(names(&g[0]), ["IMG_1.JPG", "IMG_1.AAE", "IMG_1.CR2", "IMG_1.xmp", "img_1.cr2.xmp"]);
        assert_eq!(names(&g[1]), ["tek.png"]); // tek.jpg yerinde kaldığı için tek.xmp de kalır
        // Hedefte üyelerden birinin adı doluysa hepsi aynı numarayı alır
        std::fs::write(d.join("alt").join("IMG_1.CR2"), "eski").unwrap();
        let m = send_group(&g[0], &d.join("alt"), true, &|_| {}).unwrap();
        assert_eq!(ls(&d.join("alt")), ["IMG_1 (2).AAE", "IMG_1 (2).CR2", "IMG_1 (2).JPG", "IMG_1 (2).cr2.xmp", "IMG_1 (2).xmp", "IMG_1.CR2"]);
        let u = revert_all(m.iter().rev().map(|(a, b)| Step::Back { now: b.clone(), was: a.clone() }).collect(), &|_| {});
        let mut want = all.map(String::from).to_vec();
        want.sort();
        assert_eq!((u.err, ls(&d)), (None, want));
        // Adlandırma: eşin yeni adı doluysa hiçbiri değişmez
        std::fs::write(d.join("Tatil.xmp"), "başkasının").unwrap();
        assert!(!free_for(&g[0], "Tatil") && rename_group(&g[0], "Tatil").is_err());
        assert!(d.join("IMG_1.JPG").exists() && rd(&d.join("Tatil.xmp")) == "başkasının");
        // Bir üye kilitliyse öbek bölünmez
        let hold = std::fs::OpenOptions::new().read(true).share_mode(1).open(d.join("img_1.cr2.xmp")).unwrap();
        assert!(rename_group(&g[0], "Gezi").is_err() && send_group(&g[0], &d.join("alt"), true, &|_| {}).is_err());
        assert_eq!((ls(&d).len(), ls(&d.join("alt")).len()), (11, 1));
        drop(hold);
        rename_group(&g[0], "Gezi").unwrap();
        assert!(["Gezi.JPG", "Gezi.CR2", "Gezi.xmp", "Gezi.cr2.xmp", "Gezi.AAE"].iter().all(|n| d.join(n).exists()));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_stopped_copy_leaves_nothing() {
        let d = dir("dur");
        let a = d.join("büyük.bin");
        std::fs::write(&a, vec![7u8; 8 << 20]).unwrap();
        let (a2, d2) = (a.clone(), d.clone());
        let r = std::thread::spawn(move || {
            crate::guvenli::enter(991);
            crate::guvenli::cancel(991);
            let r = send(&a2, &d2.join("alt"), false, &|_| {});
            crate::guvenli::leave();
            r
        });
        assert_eq!(r.join().unwrap().unwrap_err(), STOPPED);
        assert_eq!((std::fs::read_dir(d.join("alt")).unwrap().count(), a.exists()), (0, true));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Gerçek çöp kutusuna gidip geri gelir; kutuda iz kalmaz.
    #[test]
    fn bin_round_trip() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let d = dir("kutu");
        let v = [d.join("çöp bir.txt"), d.join("çöp iki.txt")];
        v.iter().for_each(|p| std::fs::write(p, file_name(p)).unwrap());
        let r = recycle(HWND::default(), &v);
        assert_eq!(r.len(), 2);
        for (p, b) in r {
            let b = b.expect("çöp kutusundaki yer bilinmeli");
            assert!(!p.exists() && b.exists());
            let info = b.with_file_name(file_name(&b).replacen("$R", "$I", 1));
            assert!(info.exists());
            assert_eq!(revert(&Step::Restore { bin: b.clone(), to: p.clone() }, &|_| {}).unwrap().unwrap(), p);
            assert_eq!((rd(&p), b.exists(), info.exists()), (file_name(&p), false, false));
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
