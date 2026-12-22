//! Kurma ve kaldırma. Kurulum dosyası, sonuna sıkıştırılmış dosyalar eklenmiş Better.exe'dir:
//! program açılışta bu eki bulursa görüntüleyici yerine kurulum penceresini gösterir.
//!
//! Ek düzeni: [dosya verileri] [dizin] [dizin konumu u64] [exe boyu u64] ["BTRKUR01"]
use crate::gfx::*;
use crate::icons;
use crate::shell;
use crate::util::{pcw, wide};
use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Compression::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type Res<T> = Result<T, String>;
const MAGIC: &[u8; 8] = b"BTRKUR01";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINST: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall\\Better";
/// Kurulan dosyaların listesi; kaldırırken yalnızca bunlar silinir.
const LIST: &str = "kurulum.txt";

// ---------------------------------------------------------------- paket

struct Entry {
    name: String,
    at: u64,
    packed: u64,
    raw: u64,
    crc: u32,
}
struct Pack {
    exe: PathBuf,
    exe_len: u64,
    files: Vec<Entry>,
}
fn crc32(d: &[u8]) -> u32 {
    let mut t = [0u32; 256];
    for (i, v) in t.iter_mut().enumerate() {
        *v = (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 });
    }
    !d.iter().fold(!0u32, |c, b| t[((c ^ *b as u32) & 255) as usize] ^ (c >> 8))
}
/// Çalışan exe'nin sonundaki ek; yoksa None (sıradan açılış, maliyeti tek küçük okuma).
fn pack() -> Option<Pack> {
    let exe = std::env::current_exe().ok()?;
    let mut f = File::open(&exe).ok()?;
    let end = f.seek(SeekFrom::End(-24)).ok()?;
    let mut t = [0u8; 24];
    f.read_exact(&mut t).ok()?;
    if &t[16..] != MAGIC {
        return None;
    }
    let n = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    let (dir, exe_len) = (n(&t[..8]), n(&t[8..16]));
    f.seek(SeekFrom::Start(dir)).ok()?;
    let mut d = vec![0u8; end.checked_sub(dir)? as usize];
    f.read_exact(&mut d).ok()?;
    let (mut files, mut p) = (vec![], 0);
    while p < d.len() {
        let l = u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?) as usize;
        let name = String::from_utf8(d.get(p + 2..p + 2 + l)?.to_vec()).ok()?;
        let q = d.get(p + 2 + l..p + 30 + l)?;
        files.push(Entry { name, at: n(&q[..8]), packed: n(&q[8..16]), raw: n(&q[16..24]), crc: u32::from_le_bytes(q[24..28].try_into().ok()?) });
        p += 30 + l;
    }
    Some(Pack { exe, exe_len, files })
}
fn unpack(b: &[u8], raw: usize) -> Res<Vec<u8>> {
    unsafe {
        let mut h = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h).map_err(|e| e.message())?;
        let mut o = vec![0u8; raw];
        let mut n = 0usize;
        let r = Decompress(h, Some(b.as_ptr() as *const _), b.len(), Some(o.as_mut_ptr() as *mut _), raw, Some(&mut n));
        let _ = CloseDecompressor(h);
        r.map_err(|e| e.message())?;
        if n == raw { Ok(o) } else { Err("eksik veri".into()) }
    }
}

// ---------------------------------------------------------------- yerler

struct Places {
    dir: PathBuf,
    menu: PathBuf,
    desk: PathBuf,
    root: String,
}
fn places() -> Res<Places> {
    let root = std::env::var("BETTER_KAYIT").unwrap_or("Software".into());
    // Sınamalar gerçek klasörlere dokunmasın.
    if let Some(k) = std::env::var_os("BETTER_KUR_KOK").map(PathBuf::from) {
        return Ok(Places { dir: k.join("Programs\\Better"), menu: k.join("Menu"), desk: k.join("Masa"), root });
    }
    let known = |id: &windows::core::GUID| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None).map_err(|e| e.message())?;
        let s = p.to_string().map_err(|_| "Klasör yolu okunamadı".to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    };
    Ok(Places { dir: known(&FOLDERID_UserProgramFiles)?.join("Better"), menu: known(&FOLDERID_Programs)?, desk: known(&FOLDERID_Desktop)?, root })
}
/// Kurulu kopyanın klasörü (varsa).
pub fn installed(root: &str) -> Option<PathBuf> {
    shell::text(root, UNINST, "InstallLocation").map(PathBuf::from).filter(|d| d.join("Better.exe").is_file())
}

// ---------------------------------------------------------------- işler

fn shortcut(at: &Path, exe: &Path) -> Res<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let go = || -> windows::core::Result<()> {
            l.SetPath(&HSTRING::from(exe))?;
            l.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
            l.SetDescription(w!("Hızlı fotoğraf ve video görüntüleyici"))?;
            l.SetIconLocation(&HSTRING::from(exe), 0)?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
        };
        go().map_err(|e| e.message())
    }
}
/// Kurulu klasörden çalışan Better pencerelerini kapatır ve süreçlerin bitmesini bekler.
fn close_running(dir: &Path) -> Res<()> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<(HWND, u32)>);
        let mut n = [0u16; 32];
        let k = GetClassNameW(h, &mut n) as usize;
        if String::from_utf16_lossy(&n[..k]) == "BetterPencere" {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            v.push((h, pid));
        }
        true.into()
    }
    unsafe {
        let mut v: Vec<(HWND, u32)> = vec![];
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
        for (h, pid) in v {
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) else { continue };
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            let ours = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok()
                && Path::new(&String::from_utf16_lossy(&b[..n as usize])).parent().is_some_and(|d| d.as_os_str().eq_ignore_ascii_case(dir.as_os_str()));
            let mut done = true;
            if ours {
                let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
                done = WaitForSingleObject(p, 8000) == WAIT_OBJECT_0;
            }
            let _ = CloseHandle(p);
            if !done {
                return Err("Better hâlâ açık. Kapatıp yeniden deneyin.".into());
            }
        }
    }
    Ok(())
}
fn write(at: &Path, b: &[u8]) -> Res<()> {
    let bad = |e: std::io::Error| format!("{} yazılamadı: {e}", crate::util::file_name(at));
    if let Some(d) = at.parent() {
        std::fs::create_dir_all(d).map_err(bad)?;
    }
    // Önce yanına yazılır, sonra yer değiştirir: yarıda kalan kurulum eski sürümü bozmaz.
    let tmp = at.with_extension("yeni");
    std::fs::write(&tmp, b).map_err(bad)?;
    std::fs::rename(&tmp, at).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        bad(e)
    })
}
fn install(p: &Pack, desktop: bool, step: &dyn Fn(f32)) -> Res<PathBuf> {
    let pl = places()?;
    close_running(&pl.dir)?;
    step(0.05);
    let io = |e: std::io::Error| format!("Kurulum dosyası okunamadı: {e}");
    let mut f = File::open(&p.exe).map_err(io)?;
    let mut part = |at: u64, n: u64| -> Res<Vec<u8>> {
        let mut b = vec![0u8; n as usize];
        f.seek(SeekFrom::Start(at)).map_err(io)?;
        f.read_exact(&mut b).map_err(io)?;
        Ok(b)
    };
    // Hepsi önce bellekte açılıp doğrulanır; bozuk indirmede diske hiçbir şey yazılmaz.
    let total: u64 = p.files.iter().map(|e| e.raw).sum::<u64>().max(1);
    let (mut out, mut done, mut size) = (vec![("Better.exe".to_string(), part(0, p.exe_len)?)], 0, p.exe_len);
    for e in &p.files {
        let b = unpack(&part(e.at, e.packed)?, e.raw as usize).ok().filter(|b| crc32(b) == e.crc);
        out.push((e.name.clone(), b.ok_or("Kurulum dosyası bozuk. Yeniden indirip deneyin.")?));
        done += e.raw;
        size += e.raw;
        step(0.05 + 0.65 * done as f32 / total as f32);
    }
    let n = out.len() as f32;
    for (i, (name, b)) in out.iter().enumerate() {
        write(&pl.dir.join(name), b)?;
        step(0.70 + 0.18 * (i + 1) as f32 / n);
    }
    let names: Vec<&str> = out.iter().map(|o| o.0.as_str()).chain([LIST]).collect();
    write(&pl.dir.join(LIST), names.join("\r\n").as_bytes())?;

    let exe = pl.dir.join("Better.exe");
    let _ = std::fs::create_dir_all(&pl.menu);
    shortcut(&pl.menu.join("Better.lnk"), &exe).map_err(|e| format!("Başlat menüsü kısayolu oluşturulamadı: {e}"))?;
    let lnk = pl.desk.join("Better.lnk");
    if desktop {
        let _ = std::fs::create_dir_all(&pl.desk);
        shortcut(&lnk, &exe).map_err(|e| format!("Masaüstü kısayolu oluşturulamadı: {e}"))?;
    }
    step(0.92);
    let s = exe.to_string_lossy();
    for (k, v) in [
        ("DisplayName", "Better".to_string()),
        ("DisplayVersion", VERSION.into()),
        ("Publisher", "Better".into()),
        ("DisplayIcon", format!("{s},0")),
        ("InstallLocation", pl.dir.to_string_lossy().into_owned()),
        ("UninstallString", format!("\"{s}\" --kaldir")),
        ("QuietUninstallString", format!("\"{s}\" --kaldir --sessiz")),
    ] {
        shell::put(&pl.root, UNINST, k, &v)?;
    }
    for (k, v) in [("EstimatedSize", (size / 1024) as u32), ("NoModify", 1), ("NoRepair", 1)] {
        shell::put_num(&pl.root, UNINST, k, v)?;
    }
    shell::register(&pl.root, &exe)?;
    step(1.0);
    Ok(exe)
}
fn uninstall(wipe: bool, step: &dyn Fn(f32)) -> Res<()> {
    let pl = places()?;
    let dir = installed(&pl.root).ok_or("Kurulu bir Better bulunamadı.")?;
    close_running(&dir)?;
    step(0.2);
    let exe = dir.join("Better.exe");
    let me = std::env::current_exe().unwrap_or_default();
    for l in [pl.menu.join("Better.lnk"), pl.desk.join("Better.lnk")] {
        let _ = std::fs::remove_file(l);
    }
    shell::unregister(&pl.root);
    step(0.5);
    let names = std::fs::read_to_string(dir.join(LIST)).unwrap_or_default();
    let mut left = vec![];
    for n in names.lines().map(str::trim).filter(|n| !n.is_empty() && !n.contains("..") && !Path::new(n).is_absolute()) {
        let f = dir.join(n);
        if f != exe {
            let _ = std::fs::remove_file(&f);
            if f.exists() {
                left.push(n.to_string());
            }
        }
    }
    // Yalnızca boş kalan klasörler silinir; kullanıcının koyduğu dosyalara dokunulmaz.
    let _ = std::fs::remove_dir(dir.join("lisanslar"));
    if wipe {
        if let Some(d) = crate::util::Settings::load().path.parent() {
            for f in ["ayarlar.ini", "gecmis.tsv", "listeler.tsv", "klasorler.txt"] {
                let _ = std::fs::remove_file(d.join(f));
            }
            let _ = std::fs::remove_dir(d);
        }
    }
    step(0.8);
    shell::drop_key(&pl.root, UNINST);
    if me.as_os_str().eq_ignore_ascii_case(exe.as_os_str()) {
        // Çalışan exe kendini silemez; pencere kapandıktan sonra görünmez bir komut siler.
        LATER.lock().unwrap().replace(dir);
    } else {
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::remove_dir(&dir);
    }
    step(1.0);
    if left.is_empty() { Ok(()) } else { Err(format!("Bazı dosyalar silinemedi: {}", left.join(", "))) }
}
static LATER: Mutex<Option<PathBuf>> = Mutex::new(None);
fn finish_removal() {
    use std::os::windows::process::CommandExt;
    let Some(d) = LATER.lock().unwrap().take() else { return };
    let _ = std::env::set_current_dir(std::env::temp_dir());
    // Yollar ortam değişkeninden okunur; özel karakterler komutu bozmaz.
    let _ = std::process::Command::new("cmd.exe")
        .raw_arg("/d /v:on /c \"ping -n 3 127.0.0.1 >nul & del /f /q \"!BETTER_SIL!\\Better.exe\" & rmdir \"!BETTER_SIL!\"\"")
        .env("BETTER_SIL", d)
        .creation_flags(0x0800_0000)
        .spawn();
}

// ---------------------------------------------------------------- pencere

#[derive(Clone, Copy, PartialEq, Debug)]
enum On {
    Go,
    Second,
    Opt(usize),
    Close,
    Min,
}
#[derive(Clone, PartialEq)]
enum Stage {
    Ask,
    Work,
    Done,
    Fail(String),
}
struct Ui {
    g: Gfx,
    logo: Option<Img>,
    pack: Option<Pack>,
    stage: Stage,
    update: bool,
    opts: [bool; 2],
    knob: [f32; 2],
    bar: f32,
    mouse: (f32, f32),
    over: Option<On>,
    press: Option<On>,
    hot: Vec<(R, On)>,
    exe: Option<PathBuf>,
    size: f64,
    last: Instant,
}
thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });
static STEP: AtomicU32 = AtomicU32::new(0);
static RESULT: Mutex<Option<Res<Option<PathBuf>>>> = Mutex::new(None);
const W: f32 = 520.0;
const H: f32 = 470.0;

impl Ui {
    fn removing(&self) -> bool {
        self.pack.is_none()
    }
    fn ink(&self, a: f32) -> C {
        if self.g.theme.dark { WHITE.a(a) } else { BLACK.a(a * 0.9) }
    }
    fn pill(&mut self, a: R, s: &str, strong: bool, on: On) {
        let h = (self.over == Some(on)) as u8 as f32 + (self.press == Some(on)) as u8 as f32 * 0.6;
        let q = a.h / 2.0;
        let c = if strong {
            let c = if self.removing() { self.g.theme.danger } else { self.g.theme.accent };
            c.mix(BLACK, 0.07 * h)
        } else {
            self.g.theme.fill.mix(self.g.theme.fill2, h.min(1.0))
        };
        if strong {
            self.g.shadow(a, q, 12.0, 0.16);
        }
        self.g.round(a, q, c);
        self.g.edge(a, q, if strong { 0.5 } else { 0.9 });
        let t = if strong { WHITE } else { self.ink(0.92) };
        self.g.text(s, a, Ts::new(14.5, 600).c(), t);
        self.hot.push((a, on));
    }
    /// Çizer; canlandırma sürüyorsa true döner.
    fn paint(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        let mut busy = self.stage == Stage::Work;
        let dark = self.g.theme.dark;
        let (w, h) = self.g.size();
        let full = r(0.0, 0.0, w, h);
        self.hot.clear();
        self.g.soft = true;
        self.g.begin_scene(Some(if dark { C::hex(0x1a1a1c) } else { C::hex(0xf7f8fb) }));
        for (x, y, q, c) in [(0.05, 0.08, 0.30, 0x9cc8ffu32), (0.60, 0.0, 0.24, 0xe2ccff), (1.0, 0.30, 0.28, 0xffc9de), (0.85, 1.0, 0.30, 0xffe0bd), (0.12, 1.0, 0.28, 0xbdeee2)] {
            self.g.circle(w * x, h * y, w * q, C::hex(c).a(if dark { 0.14 } else { 0.9 }));
        }
        self.g.begin_ui();
        self.g.soft = false;
        self.g.rect(full, if dark { BLACK.a(0.3) } else { WHITE.a(0.35) });

        // sol üstte logo ve ad, sağ üstte pencere düğmeleri
        if let Some(i) = &self.logo {
            self.g.contain(i, r(16.0, 14.0, 22.0, 22.0), 0.0, 1.0);
        }
        let (t, c) = (if self.removing() { "Better'ı kaldır" } else { "Better Kurulumu" }, self.ink(0.85));
        self.g.text(t, r(46.0, 14.0, 220.0, 22.0), Ts::new(12.5, 600), c);
        let q = r(w - 92.0, 8.0, 80.0, 36.0);
        self.g.panel(q, 18.0, 1.0, true);
        for (i, (ic, on)) in [(icons::MINUS, On::Min), (icons::CLOSE, On::Close)].into_iter().enumerate() {
            let c = r(q.x + 5.0 + 36.0 * i as f32, q.y + 3.0, 34.0, 30.0);
            let (hv, off) = (self.over == Some(on), on == On::Close && self.stage == Stage::Work);
            if hv && !off {
                let f = if on == On::Close { C::hex(0xe5484d) } else { self.g.theme.fill2 };
                self.g.round(c, 15.0, f);
            }
            let tc = if hv && on == On::Close && !off { WHITE } else { self.ink(if off { 0.3 } else { 0.85 }) };
            self.g.text(ic, c, Ts::icon(14.0), tc);
            self.hot.push((r(c.x - 1.0, 0.0, 36.0, 46.0), on));
        }
        let cx = w / 2.0;
        let l = r(cx - 52.0, 46.0, 104.0, 104.0);
        if let Some(i) = &self.logo {
            self.g.contain(i, l, 0.0, 1.0);
        }
        let line = |s: &mut Self, t: &str, y: f32, z: f32, b: u16, a: f32| {
            let c = s.ink(a);
            s.g.text(t, r(36.0, y, w - 72.0, z * 1.5), Ts::new(z, b).c(), c);
        };
        let rm = self.removing();
        let (head, sub) = match (&self.stage, rm) {
            (Stage::Ask, false) => ("Better".to_string(), format!("Fotoğraf, video ve medya merkezi  ·  {VERSION}")),
            (Stage::Ask, true) => ("Better kaldırılsın mı?".into(), "Fotoğraf ve videolarınıza dokunulmaz.".into()),
            (Stage::Work, false) => (if self.update { "Güncelleniyor" } else { "Kuruluyor" }.into(), "Birkaç saniye sürer.".into()),
            (Stage::Work, true) => ("Kaldırılıyor".into(), "Birkaç saniye sürer.".into()),
            (Stage::Done, false) => (if self.update { "Better güncellendi" } else { "Better kuruldu" }.into(), "Başlat menüsünde ve sağ tık → Birlikte aç listesinde.".into()),
            (Stage::Done, true) => ("Better kaldırıldı".into(), "Dosyalarınız olduğu yerde duruyor.".into()),
            (Stage::Fail(_), false) => ("Kurulamadı".into(), String::new()),
            (Stage::Fail(_), true) => ("Tamamı kaldırılamadı".into(), String::new()),
        };
        line(self, &head, 162.0, 27.0, 700, 0.97);
        line(self, &sub, 203.0, 13.5, 400, 0.66);
        let by = h - 104.0;
        match self.stage.clone() {
            Stage::Ask => {
                let rows: &[&str] = if rm { &["Ayarları, listeleri ve geçmişi de sil"] } else { &["Masaüstüne kısayol koy", "Kurulum bitince aç"] };
                let a = r(cx - 180.0, 244.0, 360.0, rows.len() as f32 * 46.0);
                self.g.panel(a, 18.0, 1.0, true);
                for (i, t) in rows.iter().enumerate() {
                    let c = r(a.x, a.y + 46.0 * i as f32, a.w, 46.0);
                    if i > 0 {
                        let l = self.g.theme.line;
                        self.g.rect(r(c.x + 18.0, c.y, c.w - 36.0, 1.0), l);
                    }
                    let to = self.opts[i] as u8 as f32;
                    let k = &mut self.knob[i];
                    *k += (to - *k) * (1.0 - (-dt * 22.0).exp());
                    if (to - *k).abs() < 0.004 { *k = to } else { busy = true }
                    let k = *k;
                    let ink = self.ink(0.92);
                    self.g.text(t, r(c.x + 18.0, c.y, c.w - 90.0, c.h), Ts::new(14.0, 500), ink);
                    let s = r(c.right() - 60.0, c.cy() - 13.0, 44.0, 26.0);
                    let off = self.g.theme.fill2;
                    self.g.round(s, 13.0, off.mix(C::hex(0x34c759), k));
                    self.g.circle(s.x + 13.0 + 18.0 * k, s.cy() + 0.8, 11.4, BLACK.a(0.16));
                    self.g.circle(s.x + 13.0 + 18.0 * k, s.cy(), 11.0, WHITE);
                    self.hot.push((c, On::Opt(i)));
                }
                let b = if rm { "Kaldır" } else if self.update { "Güncelle" } else { "Kur" };
                if rm {
                    self.pill(r(cx - 156.0, by, 150.0, 42.0), "Vazgeç", false, On::Close);
                    self.pill(r(cx + 6.0, by, 150.0, 42.0), b, true, On::Go);
                } else {
                    self.pill(r(cx - 90.0, by, 180.0, 42.0), b, true, On::Go);
                    let s = format!("Yalnızca sizin hesabınıza kurulur, yönetici izni istemez  ·  {:.0} MB", self.size);
                    line(self, &s, h - 42.0, 11.5, 400, 0.52);
                }
            }
            Stage::Work => {
                let to = f32::from_bits(STEP.load(Ordering::Relaxed));
                self.bar += (to - self.bar) * (1.0 - (-dt * 7.0).exp());
                let a = r(cx - 150.0, 286.0, 300.0, 8.0);
                let (f, ac) = (self.g.theme.fill2, self.g.theme.accent);
                self.g.round(a, 4.0, f);
                self.g.round(r(a.x, a.y, (a.w * self.bar).max(8.0), a.h), 4.0, ac);
            }
            Stage::Done if rm => self.pill(r(cx - 75.0, by, 150.0, 42.0), "Kapat", false, On::Close),
            Stage::Done => {
                let a = r(cx - 200.0, 246.0, 400.0, 74.0);
                self.g.panel(a, 18.0, 1.0, true);
                let c = self.ink(0.8);
                self.g.text("Çift tıklayınca Better açılsın istiyorsanız varsayılan yapın. Windows son onayı size bırakır.", r(a.x + 18.0, a.y + 16.0, a.w - 36.0, 44.0), Ts::new(13.0, 400).c().wrap(), c);
                self.pill(r(cx - 176.0, by, 170.0, 42.0), "Varsayılan yap…", false, On::Second);
                let (l, on) = if self.opts[1] { ("Bitti", On::Close) } else { ("Better'ı aç", On::Go) };
                self.pill(r(cx + 6.0, by, 170.0, 42.0), l, true, on);
            }
            Stage::Fail(e) => {
                let c = self.ink(0.8);
                self.g.text(&e, r(50.0, 210.0, w - 100.0, 90.0), Ts::new(13.5, 400).c().wrap(), c);
                self.pill(r(cx - 156.0, by, 150.0, 42.0), "Kapat", false, On::Close);
                self.pill(r(cx + 6.0, by, 150.0, 42.0), "Yeniden dene", true, On::Go);
            }
        }
        let _ = self.g.end(true);
        busy
    }
    fn hit(&self) -> Option<On> {
        self.hot.iter().rev().find(|h| h.0.has(self.mouse)).map(|h| h.1)
    }
    fn start(&mut self) {
        self.stage = Stage::Work;
        self.bar = 0.0;
        STEP.store(0, Ordering::Relaxed);
        let (o, p) = (self.opts, self.pack.as_ref().map(|p| p.exe.clone()));
        std::thread::spawn(move || {
            let t = Instant::now();
            let step = |v: f32| STEP.store(v.to_bits(), Ordering::Relaxed);
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let r = if p.is_some() { pack().ok_or("Kurulum dosyası okunamadı.".to_string()).and_then(|p| install(&p, o[0], &step)).map(Some) } else { uninstall(o[0], &step).map(|_| None) };
            // Çubuk dolduğu görülmeden ekran değişmesin.
            std::thread::sleep(Duration::from_millis(900).saturating_sub(t.elapsed()).max(Duration::from_millis(250)));
            *RESULT.lock().unwrap() = Some(r);
        });
    }
}

fn open(exe: &Path) {
    let _ = {
        use std::process::{Command, Stdio};
        Command::new(exe).current_dir(exe.parent().unwrap_or(exe)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    };
}
fn act(h: HWND, on: On) {
    let mut quit = false;
    UI.with(|u| {
        let Ok(mut u) = u.try_borrow_mut() else { return };
        let Some(u) = u.as_mut() else { return };
        match (on, u.stage.clone()) {
            (_, Stage::Work) if on != On::Min => {}
            (On::Close, _) => quit = true,
            (On::Min, _) => unsafe {
                let _ = ShowWindow(h, SW_MINIMIZE);
            },
            (On::Opt(i), Stage::Ask) => u.opts[i] = !u.opts[i],
            (On::Go, Stage::Done) => {
                // Enter tuşu da programı ikinci kez açmasın.
                if let Some(e) = u.exe.as_ref().filter(|_| !u.opts[1]) {
                    open(e);
                }
                quit = true;
            }
            (On::Go, _) => u.start(),
            (On::Second, _) => {
                shell::exec(h, "open", "ms-settings:defaultapps?registeredAppUser=Better");
            }
            _ => {}
        }
    });
    unsafe {
        if quit {
            let _ = DestroyWindow(h);
        } else {
            let _ = InvalidateRect(h, None, false);
        }
    }
}
fn with<T>(f: impl FnOnce(&mut Ui) -> T) -> Option<T> {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f)))
}
unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = |s: f32| ((lp.0 & 0xFFFF) as i16 as f32 / s, (lp.0 >> 16 & 0xFFFF) as i16 as f32 / s);
    match m {
        WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
        WM_NCHITTEST => {
            let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16 & 0xFFFF) as i16 as i32 };
            let _ = ScreenToClient(h, &mut p);
            let cap = with(|u| {
                let q = (p.x as f32 / u.g.scale, p.y as f32 / u.g.scale);
                q.1 < 150.0 && !u.hot.iter().any(|h| h.0.has(q))
            });
            return LRESULT(if cap == Some(true) { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            let _ = EndPaint(h, &ps);
            if with(|u| u.paint()) == Some(true) {
                SetTimer(h, 1, 10, None);
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            let r = RESULT.lock().unwrap().take();
            let mut go = false;
            with(|u| {
                match r {
                    Some(Ok(e)) => {
                        u.exe = e;
                        u.stage = Stage::Done;
                        go = !u.removing() && u.opts[1];
                    }
                    Some(Err(e)) => u.stage = Stage::Fail(e),
                    None => {}
                }
                if u.stage != Stage::Work && u.knob.iter().zip(u.opts).all(|(k, o)| *k == o as u8 as f32) {
                    let _ = KillTimer(h, 1);
                }
                if go {
                    if let Some(e) = &u.exe {
                        open(e);
                    }
                }
            });
            let _ = InvalidateRect(h, None, false);
            return LRESULT(0);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            with(|u| {
                u.mouse = if m == WM_MOUSEMOVE { at(u.g.scale) } else { (-1.0, -1.0) };
                u.over = u.hit();
            });
            if m == WM_MOUSEMOVE {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            }
            let _ = InvalidateRect(h, None, false);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            // Konum iletinin kendisinden alınır: dokunmatikte önceden fare hareketi gelmez.
            with(|u| {
                u.mouse = at(u.g.scale);
                u.press = u.hit();
            });
            SetCapture(h);
            let _ = InvalidateRect(h, None, false);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Some(Some(on)) = with(|u| {
                u.mouse = at(u.g.scale);
                u.press.take().filter(|p| u.hit() == Some(*p))
            }) {
                act(h, on);
            } else {
                let _ = InvalidateRect(h, None, false);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            match wp.0 as u16 {
                0x0D => act(h, On::Go),
                0x1B => act(h, On::Close),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            act(h, On::Close);
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let q = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, q.left, q.top, q.right - q.left, q.bottom - q.top, SWP_NOZORDER | SWP_NOACTIVATE);
            with(|u| u.g.resize((q.right - q.left) as u32, (q.bottom - q.top) as u32, (wp.0 & 0xFFFF) as f32 / 96.0));
            let _ = InvalidateRect(h, None, false);
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

/// Kurulum ya da kaldırma açılışıysa işi yapar ve true döner.
pub fn run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |k: &str| args.iter().any(|a| a.eq_ignore_ascii_case(k));
    let rm = has("--kaldir");
    let p = if rm { None } else { pack() };
    if !rm && p.is_none() {
        return false;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Ole::OleInitialize(None);
    }
    if has("--sessiz") || has("/S") {
        let r = match &p {
            Some(p) => install(p, !has("--kisayolsuz"), &|_| {}).map(|_| ()),
            None => uninstall(false, &|_| {}),
        };
        if let Err(e) = &r {
            eprintln!("{e}");
        }
        finish_removal();
        std::process::exit(r.is_err() as i32);
    }
    if let Err(e) = window(p) {
        unsafe {
            MessageBoxW(None, pcw(&wide(&format!("Kurulum penceresi açılamadı.\n\n{e}"))), w!("Better"), MB_ICONERROR);
        }
    }
    finish_removal();
    std::process::exit(0);
}
fn window(p: Option<Pack>) -> Res<()> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.message())?.into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hIcon: LoadIconW(inst, windows::core::PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("BetterKurulum"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let mon = MonitorFromPoint(c, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        let (w, h) = ((W * s) as i32, (H * s) as i32);
        let k = mi.rcWork;
        let title = if p.is_some() { w!("Better Kurulumu") } else { w!("Better'ı kaldır") };
        let quiet = crate::util::hidden();
        let (mut x, mut y, mut ex) = ((k.left + k.right - w) / 2, (k.top + k.bottom - h) / 2, WS_EX_NOREDIRECTIONBITMAP);
        if quiet {
            (x, y) = (crate::util::OFF, crate::util::OFF);
            ex |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        }
        let hwnd = CreateWindowExW(ex, w!("BetterKurulum"), title, WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, None, None, inst, None).map_err(|e| e.message())?;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as *const _, 4);
        let dark = shell::system_dark();
        crate::dark_frame(hwnd, dark);
        let g = Gfx::new(hwnd, w as u32, h as u32, s, dark).map_err(|e| e.message())?;
        let logo = crate::decode::from_memory(include_bytes!("../varlik/simge.svg"), 256).ok().and_then(|p| upload(&p).ok()).and_then(|t| g.img(&t));
        let size = p.as_ref().map_or(0.0, |p| (p.exe_len + p.files.iter().map(|f| f.raw).sum::<u64>()) as f64 / 1048576.0);
        let update = places().is_ok_and(|p| installed(&p.root).is_some());
        let opts = if p.is_some() { [true, true] } else { [false, false] };
        let ui = Ui {
            g, logo, update, opts, size,
            pack: p,
            stage: Stage::Ask,
            knob: opts.map(|o| o as u8 as f32),
            bar: 0.0,
            mouse: (-1.0, -1.0),
            over: None,
            press: None,
            hot: vec![],
            exe: None,
            last: Instant::now(),
        };
        UI.with(|u| *u.borrow_mut() = Some(ui));
        with(|u| u.paint());
        let _ = ShowWindow(hwnd, if quiet { SW_SHOWNOACTIVATE } else { SW_SHOW });
        if !quiet {
            let _ = SetForegroundWindow(hwnd);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc() {
        assert_eq!(crc32(b"123456789"), 0xCBF43926);
    }
}
