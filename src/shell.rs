//! Windows kabuğu: iletişim kutuları, pano, çöp kutusu, dosya ilişkilendirme.
use crate::dil::tr;
use crate::decode::Pix;
use crate::util::{pcw, wide, wpath};
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn item_path(i: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let p = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}
pub enum Pick {
    Media,
    Subs,
    Image,
    Lyrics,
    Folder,
}
pub fn open_dialog(hwnd: HWND, what: Pick) -> Option<PathBuf> {
    // Sınama kipinde iletişim kutusu açılmaz; seçim ortam değişkeninden gelir.
    if crate::util::hidden() {
        return std::env::var_os("BETTER_SEC").map(PathBuf::from);
    }
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let mk = |v: Vec<&str>| HSTRING::from(v.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
        let pat = match what {
            Pick::Subs => mk(crate::formats::SUBS.to_vec()),
            Pick::Image => mk(vec!["jpg", "jpeg", "png", "webp", "bmp", "heic", "avif", "tif", "tiff", "gif"]),
            Pick::Lyrics => mk(vec!["lrc", "txt"]),
            _ => mk(crate::formats::all_exts().collect()),
        };
        match what {
            Pick::Folder => {
                let _ = d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
            }
            _ => {
                let n = match what {
                    Pick::Subs => if crate::dil::en() { w!("Subtitles") } else { w!("Altyazılar") },
                    Pick::Image => if crate::dil::en() { w!("Pictures") } else { w!("Görseller") },
                    Pick::Lyrics => if crate::dil::en() { w!("Lyrics") } else { w!("Şarkı sözleri") },
                    _ => if crate::dil::en() { w!("Photos, videos, music and lists") } else { w!("Fotoğraf, video, müzik ve listeler") },
                };
                let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: n, pszSpec: PCWSTR(pat.as_ptr()) }, COMDLG_FILTERSPEC { pszName: if crate::dil::en() { w!("All files") } else { w!("Tüm dosyalar") }, pszSpec: w!("*.*") }]);
            }
        }
        d.Show(hwnd).ok()?;
        item_path(&d.GetResult().ok()?)
    }
}
pub fn save_dialog(hwnd: HWND, suggested: &Path, label: &str, ext: &str) -> Option<PathBuf> {
    if crate::util::hidden() {
        return Some(std::env::var_os("BETTER_HEDEF").map_or(suggested.to_path_buf(), PathBuf::from));
    }
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let (l, p, e) = (HSTRING::from(label), HSTRING::from(format!("*.{ext}")), HSTRING::from(ext));
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(l.as_ptr()), pszSpec: PCWSTR(p.as_ptr()) }]);
        let _ = d.SetDefaultExtension(&e);
        if let Some(f) = suggested.file_name() {
            let _ = d.SetFileName(&HSTRING::from(f));
        }
        if let Some(dir) = suggested.parent().filter(|d| d.is_dir()) {
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(pcw(&wpath(dir)), None) {
                let _ = d.SetFolder(&i);
            }
        }
        d.Show(hwnd).ok()?;
        item_path(&d.GetResult().ok()?)
    }
}
/// Kitaplık ve program aramalarından açılan dosyanın klasörünü çıkarır.
pub fn safe_folder() {
    use windows::Win32::System::{LibraryLoader::SetDllDirectoryW, SystemInformation::GetSystemDirectoryW};
    let mut b = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(Some(&mut b)) } as usize;
    if n > 0 && n < b.len() {
        let _ = std::env::set_current_dir(String::from_utf16_lossy(&b[..n]));
    }
    unsafe {
        let _ = SetDllDirectoryW(w!(""));
    }
}
/// Ağ yayınlarından alınan kareler için varsayılan klasör.
pub fn save_dir() -> PathBuf {
    crate::library::default_dirs().into_iter().nth(1).unwrap_or_else(std::env::temp_dir)
}
pub fn reveal(p: &Path) {
    unsafe {
        let id = ILCreateFromPathW(pcw(&wpath(p)));
        if !id.is_null() {
            let _ = SHOpenFolderAndSelectItems(id, None, 0);
            ILFree(Some(id));
        }
    }
}
pub fn exec(hwnd: HWND, verb: &str, target: &str) -> bool {
    unsafe { ShellExecuteW(hwnd, pcw(&wide(verb)), pcw(&wide(target)), None, None, SW_SHOWNORMAL).0 as isize > 32 }
}
pub fn open_with(hwnd: HWND, p: &Path) {
    let f = wpath(p);
    let i = OPENASINFO { pcszFile: pcw(&f), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC };
    unsafe {
        let _ = SHOpenWithDialog(hwnd, &i);
    }
}
pub fn wallpaper(p: &Path) -> bool {
    let v = wpath(p);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(v.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}

struct Clip;
impl Clip {
    fn open(h: HWND) -> Option<Clip> {
        for _ in 0..8 {
            if unsafe { OpenClipboard(h) }.is_ok() {
                return Some(Clip);
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        None
    }
    unsafe fn put(&self, fmt: u32, d: &[u8]) -> bool {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, d.len()) else { return false };
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
        let _ = GlobalUnlock(g);
        SetClipboardData(fmt, HANDLE(g.0)).is_ok()
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
fn bytes16(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|c| c.to_le_bytes()).collect()
}
pub fn copy_text(h: HWND, s: &str) -> bool {
    let Some(c) = Clip::open(h) else { return false };
    unsafe {
        let _ = EmptyClipboard();
        c.put(13, &bytes16(&wide(s)))
    }
}
pub fn paste_text(h: HWND) -> Option<String> {
    let _c = Clip::open(h)?;
    unsafe {
        let d = GetClipboardData(13).ok()?;
        let g = HGLOBAL(d.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let max = GlobalSize(g) / 2;
        let s = std::slice::from_raw_parts(p, max);
        let n = s.iter().position(|c| *c == 0).unwrap_or(max);
        let r = String::from_utf16_lossy(&s[..n]);
        let _ = GlobalUnlock(g);
        Some(r)
    }
}
/// Dosyaları Gezgin'e yapıştırılabilir biçimde panoya koyar.
pub fn copy_files(h: HWND, v: &[PathBuf]) -> bool {
    let mut d = vec![];
    for n in [20u32, 0, 0, 0, 1] {
        d.extend_from_slice(&n.to_le_bytes());
    }
    v.iter().for_each(|f| d.extend(bytes16(&wpath(f))));
    d.extend([0, 0]);
    let Some(c) = Clip::open(h) else { return false };
    unsafe {
        let _ = EmptyClipboard();
        c.put(15, &d)
    }
}
/// Dosyayı (Gezgin'e yapıştırılabilir) ve varsa görüntüyü birlikte panoya koyar.
pub fn copy_media(h: HWND, file: Option<&Path>, img: Option<&Pix>) -> bool {
    // Büyük veriler pano açılmadan hazırlanır.
    let dib = img.map(|p| {
        let mut d = Vec::with_capacity(40 + p.data.len());
        for v in [40u32, p.w, p.h, 1 | 32 << 16, 0, p.data.len() as u32, 0, 0, 0, 0] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        for r in p.data.chunks_exact(p.w as usize * 4).rev() {
            d.extend_from_slice(r);
        }
        d
    });
    let png = img.filter(|p| !p.opaque).and_then(|p| crate::export::encode(p, crate::export::Fmt::Png, 1.0).ok());
    let Some(c) = Clip::open(h) else { return false };
    unsafe {
        let _ = EmptyClipboard();
        let mut ok = false;
        if let Some(f) = file {
            let mut d = vec![];
            for v in [20u32, 0, 0, 0, 1] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend(bytes16(&wpath(f)));
            d.extend([0, 0]);
            ok |= c.put(15, &d);
        }
        if let Some(d) = png {
            ok |= c.put(RegisterClipboardFormatW(w!("PNG")), &d);
        }
        if let Some(d) = dib {
            ok |= c.put(8, &d);
        }
        ok
    }
}
/// Windows karşıtlık teması açıksa pencere, yazı, vurgu ve vurgu üstü yazı renkleri (0xRRGGBB).
pub fn contrast() -> Option<[u32; 4]> {
    use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT};
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    #[cfg(feature = "arac")]
    match std::env::var("BETTER_KARSITLIK").as_deref() {
        Ok("koyu") => return Some([0x202020, 0xffffff, 0x8ee3f0, 0x263b50]),
        Ok("acik") => return Some([0xffffff, 0x000000, 0x903909, 0xffffff]),
        _ => {}
    }
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some(&mut h as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
        (h.dwFlags & HCF_HIGHCONTRASTON).0.ne(&0).then(|| {
            [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT].map(|i| {
                let c = GetSysColor(i);
                (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
            })
        })
    }
}
/// Windows'un "animasyon etkileri" ayarı.
pub fn motion() -> bool {
    let mut on = windows::Win32::Foundation::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}
pub fn set_topmost(h: HWND, on: bool) {
    unsafe {
        let _ = SetWindowPos(h, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
pub fn system_dark() -> bool {
    unsafe {
        let (mut v, mut n) = (1u32, 4u32);
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n));
        v == 0
    }
}

// ---------------------------------------------------------------- Dosya ilişkilendirme

/// Sayısal kayıt değeri.
pub fn put_num(root: &str, key: &str, name: &str, val: u32) -> Result<(), String> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{key}"))), pcw(&wide(name)), REG_DWORD.0, Some(&val as *const u32 as *const _), 4).ok().map_err(|e| e.message()) }
}
pub fn drop_key(root: &str, key: &str) {
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{key}"))));
    }
}
pub fn put(root: &str, key: &str, name: &str, val: &str) -> Result<(), String> {
    unsafe {
        let mut k = HKEY::default();
        RegCreateKeyW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{key}"))), &mut k).ok().map_err(|e| e.message())?;
        let n = wide(name);
        let r = RegSetValueExW(k, if name.is_empty() { PCWSTR::null() } else { pcw(&n) }, 0, REG_SZ, Some(&bytes16(&wide(val)))).ok();
        let _ = RegCloseKey(k);
        r.map_err(|e| e.message())
    }
}
pub fn text(root: &str, key: &str, name: &str) -> Option<String> {
    unsafe {
        let mut b = vec![0u16; 1200];
        let mut n = 2400u32;
        let r = RegGetValueW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{key}"))), pcw(&wide(name)), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n));
        r.is_ok().then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
    }
}
const CAP: &str = "Better\\Capabilities";
const IDS: [&str; 5] = ["Goruntu", "Video", "Ses", "Liste", "Belge"];
/// Kaydın hangi exe ve sürümle yapıldığı; program taşınınca ya da güncellenince yenilenir.
fn stamp(exe: &Path) -> String {
    format!("{} | {}", env!("CARGO_PKG_VERSION"), exe.display())
}
/// Taşınabilir programı ilk açılışta (ve her taşındığında) Windows'a tanıtır.
pub fn ensure_registered() {
    let Ok(exe) = std::env::current_exe() else { return };
    let test = std::env::var("BETTER_KAYIT").ok();
    // Zip içinden ya da geçici klasörden çalışırken kalıcı kayıt yapılmaz: yol birazdan yok olur.
    if test.is_none() && (std::env::var_os("BETTER_AYAR").is_some() || exe.starts_with(std::env::temp_dir())) {
        return;
    }
    let root = test.as_deref().unwrap_or("Software");
    // Kurulu bir kopya varken başka klasördeki taşınabilir kopya kaydı üstlenmez.
    if crate::kur::installed(root).is_some_and(|d| !exe.starts_with(d)) {
        return;
    }
    if text(root, CAP, "Kayit") != Some(stamp(&exe)) {
        let _ = register(root, &exe);
    }
}
/// "Birlikte aç" ve "Varsayılan uygulamalar" listelerine ekler (yalnızca bu kullanıcı).
/// Varsayılanı değiştirmez; Windows bu seçimi yalnızca kullanıcıya bırakır.
pub fn register(root: &str, exe: &Path) -> Result<(), String> {
    if text(root, "RegisteredApplications", "Vitrin").is_some() {
        remove(root, "Vitrin");
    }
    let mark = stamp(exe);
    let exe = exe.to_string_lossy();
    let (icon, cmd) = (format!("{exe},0"), format!("\"{exe}\" \"%1\""));
    put(root, CAP, "ApplicationName", "Better")?;
    put(root, CAP, "ApplicationDescription", tr("Hızlı fotoğraf ve video görüntüleyici", "Fast photo and video viewer"))?;
    put(root, CAP, "ApplicationIcon", &icon)?;
    // Dosya adıyla da tanınsın: "Başka uygulama seç" penceresi buraya da bakar.
    let app = "Classes\\Applications\\Better.exe";
    put(root, app, "FriendlyAppName", "Better")?;
    put(root, &format!("{app}\\DefaultIcon"), "", &icon)?;
    put(root, &format!("{app}\\shell\\open\\command"), "", &cmd)?;
    let images = |pdf: bool| crate::formats::IMAGES.iter().filter(|(k, _)| (*k == crate::formats::Kind::Pdf) == pdf).flat_map(|(_, v)| v.iter().copied()).collect::<Vec<_>>();
    for (id, name, exts) in [
        (IDS[0], tr("Görüntü", "Picture"), images(false)),
        (IDS[1], "Video", crate::formats::VIDEOS.to_vec()),
        (IDS[2], tr("Ses", "Sound"), crate::formats::AUDIOS.to_vec()),
        (IDS[3], tr("Oynatma listesi", "Playlist"), crate::formats::PLAYLISTS.to_vec()),
        (IDS[4], tr("PDF belgesi", "PDF document"), images(true)),
    ] {
        let id = format!("Better.{id}");
        put(root, &format!("Classes\\{id}"), "", name)?;
        put(root, &format!("Classes\\{id}\\Application"), "ApplicationName", "Better")?;
        put(root, &format!("Classes\\{id}\\Application"), "ApplicationIcon", &icon)?;
        put(root, &format!("Classes\\{id}\\DefaultIcon"), "", &icon)?;
        put(root, &format!("Classes\\{id}\\shell\\open\\command"), "", &cmd)?;
        for e in exts {
            // .ts ve .mod gibi uzantılar başka dosya türleriyle çakışır; "Birlikte aç"ta görünmeleri yeterli.
            put(root, &format!("Classes\\.{e}\\OpenWithProgids"), &id, "")?;
            put(root, &format!("{app}\\SupportedTypes"), &format!(".{e}"), "")?;
            if !matches!(e, "ts" | "mod" | "pic" | "raw") {
                put(root, &format!("{CAP}\\FileAssociations"), &format!(".{e}"), &id)?;
            }
        }
    }
    put(root, "RegisteredApplications", "Better", &format!("{root}\\{CAP}"))?;
    // En son yazılır: yarıda kalan kayıt bir sonraki açılışta tamamlanır.
    put(root, CAP, "Kayit", &mark)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
/// Programın tüm kaydını siler.
pub fn unregister(root: &str) {
    remove(root, "Better");
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}
/// Anahtarı yalnızca içinde hiçbir değer ve alt anahtar yoksa siler; başka programların kayıtlarına dokunmaz.
unsafe fn drop_empty(k: &str) {
    let k = wide(k);
    let mut h = HKEY::default();
    if RegOpenKeyExW(HKEY_CURRENT_USER, pcw(&k), 0, KEY_READ, &mut h).is_err() {
        return;
    }
    let (mut subs, mut vals) = (1u32, 1u32);
    let ok = RegQueryInfoKeyW(h, windows::core::PWSTR::null(), None, None, Some(&mut subs), None, None, Some(&mut vals), None, None, None, None).is_ok();
    let _ = RegCloseKey(h);
    if ok && subs == 0 && vals == 0 {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, pcw(&k));
    }
}
/// Verilen adla yapılmış kaydı siler.
fn remove(root: &str, name: &str) {
    unsafe {
        let del = |k: &str| {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{k}"))));
        };
        let val = |k: &str, v: &str| {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{k}"))), pcw(&wide(v)));
        };
        del(name);
        del(&format!("Classes\\Applications\\{name}.exe"));
        val("RegisteredApplications", name);
        for id in IDS {
            del(&format!("Classes\\{name}.{id}"));
            for e in crate::formats::all_exts() {
                val(&format!("Classes\\.{e}\\OpenWithProgids"), &format!("{name}.{id}"));
            }
        }
        for e in crate::formats::all_exts() {
            for k in [format!("{root}\\Classes\\.{e}\\OpenWithProgids"), format!("{root}\\Classes\\.{e}")] {
                drop_empty(&k);
            }
        }
    }
}
/// Klasördeki değişiklikleri izler; her değişiklik demetinde `f` çağrılır, false dönerse durur.
pub fn watch(dir: &Path, f: impl Fn() -> bool + Send + 'static) {
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Threading::WaitForSingleObject;
    let d = wpath(dir);
    std::thread::spawn(move || unsafe {
        let Ok(h) = FindFirstChangeNotificationW(pcw(&d), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE) else { return };
        loop {
            let w = WaitForSingleObject(h, 2000);
            if w == WAIT_OBJECT_0 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let _ = FindNextChangeNotification(h);
                while WaitForSingleObject(h, 0) == WAIT_OBJECT_0 {
                    let _ = FindNextChangeNotification(h);
                }
                if !f() {
                    break;
                }
            } else if w != WAIT_TIMEOUT {
                break;
            }
        }
        let _ = FindCloseChangeNotification(h);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_roundtrip() {
        // Gerçek ilişkilendirmelere dokunmadan ayrı bir anahtar altında denenir.
        let root = "Software\\BetterTest";
        // Eski adla kalmış kayıt da temizlenmeli.
        put(root, "RegisteredApplications", "Vitrin", "x").unwrap();
        put(root, "Classes\\.png\\OpenWithProgids", "Vitrin.Goruntu", "").unwrap();
        let exe = Path::new("C:\\x y\\Better.exe");
        register(root, exe).unwrap();
        let get = |k: &str, v: &str| text(root, k, v);
        assert_eq!(get("Classes\\Better.Video\\shell\\open\\command", "").unwrap(), "\"C:\\x y\\Better.exe\" \"%1\"");
        assert_eq!(get("Better\\Capabilities\\FileAssociations", ".mkv").unwrap(), "Better.Video");
        assert!(get("Better\\Capabilities\\FileAssociations", ".ts").is_none());
        assert!(get("Classes\\.png\\OpenWithProgids", "Better.Goruntu").is_some());
        assert!(get("Classes\\.pdf\\OpenWithProgids", "Better.Belge").is_some());
        assert!(get("Classes\\.png\\OpenWithProgids", "Vitrin.Goruntu").is_none());
        assert_eq!(get(CAP, "Kayit").unwrap(), stamp(exe));
        // Başka programın kaydı kalmalı, Better'ın açtığı boş anahtarlar kalmamalı.
        put(root, "Classes\\.mkv\\OpenWithProgids", "Baska.Video", "").unwrap();
        remove(root, "Better");
        let there = |k: &str| unsafe {
            let mut h = HKEY::default();
            let ok = RegOpenKeyExW(HKEY_CURRENT_USER, pcw(&wide(&format!("{root}\\{k}"))), 0, KEY_READ, &mut h).is_ok();
            let _ = RegCloseKey(h);
            ok
        };
        assert!(there("Classes\\.mkv\\OpenWithProgids") && !there("Classes\\.264") && !there("Classes\\.png"));
        assert!(get("Better\\Capabilities\\FileAssociations", ".mkv").is_none());
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, pcw(&wide(root)));
        }
    }
}

/// Pencerenin bulunduğu ekranın renk profili. sRGB ise ya da Windows renkleri kendisi yönetiyorsa `None`.
pub fn monitor_profile(h: isize) -> Option<Vec<u8>> {
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::ColorSystem::GetICMProfileW;
    #[cfg(feature = "arac")]
    if let Some(p) = std::env::var_os("BETTER_RENK") {
        return std::fs::read(p).ok();
    }
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(MonitorFromWindow(HWND(h as *mut _), MONITOR_DEFAULTTONEAREST), &mut mi.monitorInfo).as_bool() {
            return None;
        }
        // HDR ya da otomatik renk yönetimi açıksa çeviriyi Windows yapar; iki kez yapılmamalı.
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_ok() {
            let (mut p, mut m) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, p.as_mut_ptr(), &mut nm, m.as_mut_ptr(), None).is_ok() {
                for p in &p[..np as usize] {
                    let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                    s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&s) as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
                    let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
                    c.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, size: size_of_val(&c) as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
                    let same = DisplayConfigGetDeviceInfo(&mut s.header) == 0 && s.viewGdiDeviceName == mi.szDevice;
                    if same && DisplayConfigGetDeviceInfo(&mut c.header) == 0 && c.Anonymous.value & 2 != 0 {
                        return None;
                    }
                }
            }
        }
        let dc = CreateDCW(windows::core::PCWSTR(mi.szDevice.as_ptr()), None, None, None);
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32;
        let ok = GetICMProfileW(dc, &mut n, windows::core::PWSTR(b.as_mut_ptr())).as_bool();
        let _ = DeleteDC(dc);
        let path = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?]);
        ok.then(|| std::fs::read(path).ok()).flatten().filter(|p| crate::decode::foreign(p))
    }
}
