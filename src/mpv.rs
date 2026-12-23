//! libmpv'nin çalışma anında yüklenen ince sarmalayıcısı.
//! DLL yalnızca ilk video/ses açıldığında yüklenir; böylece fotoğraf açılışı hiç yavaşlamaz.
use crate::dil::tr;
use crate::trf;
use crate::decode::Pix;
use crate::guvenli::Out;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::PCSTR;
use windows::Win32::System::LibraryLoader::*;

#[repr(C)]
pub struct Event {
    pub id: c_int,
    pub error: c_int,
    pub userdata: u64,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct EventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct EventEndFile {
    pub reason: c_int,
    pub error: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union NodeU {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double: f64,
    pub list: *mut NodeList,
    pub ba: *mut ByteArray,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Node {
    pub u: NodeU,
    pub format: c_int,
}
#[repr(C)]
pub struct NodeList {
    pub num: c_int,
    pub values: *mut Node,
    pub keys: *mut *mut c_char,
}
#[repr(C)]
pub struct ByteArray {
    pub data: *mut c_void,
    pub size: usize,
}

pub const F_STRING: c_int = 1;
pub const F_FLAG: c_int = 3;
pub const F_INT64: c_int = 4;
pub const F_DOUBLE: c_int = 5;
pub const F_NODE: c_int = 6;
const F_ARRAY: c_int = 7;
const F_MAP: c_int = 8;
const F_BYTES: c_int = 9;

pub const EV_NONE: c_int = 0;
pub const EV_SHUTDOWN: c_int = 1;
pub const EV_LOG: c_int = 2;
pub const EV_COMMAND_REPLY: c_int = 5;
pub const EV_END_FILE: c_int = 7;
pub const EV_FILE_LOADED: c_int = 8;
pub const EV_PLAYBACK_RESTART: c_int = 21;
pub const EV_PROPERTY: c_int = 22;

type H = *mut c_void;
macro_rules! api { ($($n:ident : fn($($t:ty),*) $(-> $r:ty)?;)*) => {
    #[allow(non_snake_case)]
    struct Api { $($n: unsafe extern "C" fn($($t),*) $(-> $r)?,)* }
    impl Api { unsafe fn load(m: windows::Win32::Foundation::HMODULE) -> Option<Api> { Some(Api { $($n: {
        let p = GetProcAddress(m, PCSTR(concat!("mpv_", stringify!($n), "\0").as_ptr()))?; std::mem::transmute(p) },)* }) } }
} }
api! {
    create: fn() -> H;
    initialize: fn(H) -> c_int;
    terminate_destroy: fn(H);
    set_option_string: fn(H, *const c_char, *const c_char) -> c_int;
    command: fn(H, *const *const c_char) -> c_int;
    command_async: fn(H, u64, *const *const c_char) -> c_int;
    command_ret: fn(H, *const *const c_char, *mut Node) -> c_int;
    set_property_async: fn(H, u64, *const c_char, c_int, *mut c_void) -> c_int;
    get_property: fn(H, *const c_char, c_int, *mut c_void) -> c_int;
    observe_property: fn(H, u64, *const c_char, c_int) -> c_int;
    wait_event: fn(H, f64) -> *mut Event;
    set_wakeup_callback: fn(H, unsafe extern "C" fn(*mut c_void), *mut c_void);
    request_log_messages: fn(H, *const c_char) -> c_int;
    error_string: fn(c_int) -> *const c_char;
    free_node_contents: fn(*mut Node);
}

static API: OnceLock<Option<Api>> = OnceLock::new();
fn api() -> Option<&'static Api> {
    API.get_or_init(|| unsafe {
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        // Yalnızca program klasöründen yüklenir; PATH'teki yabancı bir DLL devreye giremez.
        let p = crate::util::wpath(&dir.join("libmpv-2.dll"));
        let m = LoadLibraryExW(crate::util::pcw(&p), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        Api::load(m)
    })
    .as_ref()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    None,
    Str(String),
    Flag(bool),
    Int(i64),
    Num(f64),
    List(Vec<Val>),
    Map(Vec<(String, Val)>),
    Bytes(Vec<u8>),
}
impl Val {
    pub fn get(&self, k: &str) -> &Val {
        if let Val::Map(m) = self {
            if let Some((_, v)) = m.iter().find(|(n, _)| n == k) {
                return v;
            }
        }
        &Val::None
    }
    pub fn str(&self) -> &str {
        if let Val::Str(s) = self { s } else { "" }
    }
    pub fn int(&self) -> i64 {
        match self {
            Val::Int(i) => *i,
            Val::Num(n) => *n as i64,
            _ => 0,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Val::Int(i) => *i as f64,
            Val::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn flag(&self) -> bool {
        matches!(self, Val::Flag(true))
    }
    pub fn list(&self) -> &[Val] {
        if let Val::List(l) = self { l } else { &[] }
    }
}
unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}
unsafe fn conv(n: &Node) -> Val {
    match n.format {
        F_STRING => Val::Str(cstr(n.u.string)),
        F_FLAG => Val::Flag(n.u.flag != 0),
        F_INT64 => Val::Int(n.u.int64),
        F_DOUBLE => Val::Num(n.u.double),
        F_ARRAY | F_MAP => {
            let l = &*n.u.list;
            let it = (0..l.num as usize).map(|i| conv(&*l.values.add(i)));
            if n.format == F_ARRAY {
                Val::List(it.collect())
            } else {
                Val::Map(it.enumerate().map(|(i, v)| (cstr(*l.keys.add(i)), v)).collect())
            }
        }
        F_BYTES => {
            let b = &*n.u.ba;
            Val::Bytes(std::slice::from_raw_parts(b.data as *const u8, b.size).to_vec())
        }
        _ => Val::None,
    }
}
pub unsafe fn prop_val(p: &EventProperty) -> Val {
    if p.data.is_null() {
        return Val::None;
    }
    match p.format {
        F_FLAG => Val::Flag(*(p.data as *const c_int) != 0),
        F_INT64 => Val::Int(*(p.data as *const i64)),
        F_DOUBLE => Val::Num(*(p.data as *const f64)),
        F_STRING => Val::Str(cstr(*(p.data as *const *const c_char))),
        F_NODE => conv(&*(p.data as *const Node)),
        _ => Val::None,
    }
}

pub struct Mpv(H);
unsafe impl Send for Mpv {}
impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (api().unwrap().terminate_destroy)(self.0) }
    }
}
fn with_args<R>(args: &[&str], f: impl FnOnce(*const *const c_char) -> R) -> R {
    let c: Vec<CString> = args.iter().map(|a| CString::new(a.replace('\0', "")).unwrap()).collect();
    let mut p: Vec<*const c_char> = c.iter().map(|c| c.as_ptr()).collect();
    p.push(std::ptr::null());
    f(p.as_ptr())
}
impl Mpv {
    pub fn new(opts: &[(&str, &str)]) -> Result<Mpv, String> {
        let a = api().ok_or(tr("libmpv-2.dll program klasöründe bulunamadı", "libmpv-2.dll wasn't found in the program folder"))?;
        unsafe {
            let h = (a.create)();
            if h.is_null() {
                return Err(tr("Video motoru başlatılamadı", "The video engine couldn't be started").into());
            }
            let m = Mpv(h);
            // Kullanıcının mpv.conf dosyası ve betikleri bu uygulamayı etkilemesin.
            for (k, v) in [("config", "no"), ("load-scripts", "no"), ("terminal", "no"), ("ytdl", "no"), ("osc", "no"), ("input-default-bindings", "no")].iter().chain(opts) {
                let (kc, vc) = (CString::new(*k).unwrap(), CString::new(*v).map_err(|e| e.to_string())?);
                let r = (a.set_option_string)(h, kc.as_ptr(), vc.as_ptr());
                if r < 0 && std::env::var_os("BETTER_GUNLUK").is_some() {
                    eprintln!("mpv seçeneği reddedildi: {k}={v}: {}", cstr((a.error_string)(r)));
                }
            }
            if std::env::var_os("BETTER_GUNLUK").is_some() {
                (a.request_log_messages)(h, c"warn".as_ptr());
            }
            let r = (a.initialize)(h);
            if r < 0 {
                return Err(cstr((a.error_string)(r)));
            }
            Ok(m)
        }
    }
    pub fn set_wakeup(&self, cb: unsafe extern "C" fn(*mut c_void), ctx: *mut c_void) {
        unsafe { (api().unwrap().set_wakeup_callback)(self.0, cb, ctx) }
    }
    pub fn cmd(&self, args: &[&str]) -> Result<(), String> {
        let r = with_args(args, |p| unsafe { (api().unwrap().command)(self.0, p) });
        if r < 0 { Err(err(r)) } else { Ok(()) }
    }
    /// Eksi değer: komut kuyruğa hiç alınmadı, yanıtı da gelmeyecek.
    pub fn cmd_async(&self, id: u64, args: &[&str]) -> i32 {
        with_args(args, |p| unsafe { (api().unwrap().command_async)(self.0, id, p) })
    }
    pub fn cmd_ret(&self, args: &[&str]) -> Result<Val, String> {
        unsafe {
            let mut n: Node = std::mem::zeroed();
            let r = with_args(args, |p| (api().unwrap().command_ret)(self.0, p, &mut n));
            if r < 0 {
                return Err(err(r));
            }
            let v = conv(&n);
            (api().unwrap().free_node_contents)(&mut n);
            Ok(v)
        }
    }
    pub fn set(&self, name: &str, v: &str) {
        let (n, v) = (CString::new(name).unwrap(), CString::new(v).unwrap_or_default());
        let mut p = v.as_ptr();
        unsafe { (api().unwrap().set_property_async)(self.0, 0, n.as_ptr(), F_STRING, &mut p as *mut _ as *mut c_void) };
    }
    pub fn get(&self, name: &str) -> Val {
        let n = CString::new(name).unwrap();
        unsafe {
            let mut node: Node = std::mem::zeroed();
            if (api().unwrap().get_property)(self.0, n.as_ptr(), F_NODE, &mut node as *mut _ as *mut c_void) < 0 {
                return Val::None;
            }
            let v = conv(&node);
            (api().unwrap().free_node_contents)(&mut node);
            v
        }
    }
    pub fn observe(&self, id: u64, name: &str, fmt: c_int) {
        let n = CString::new(name).unwrap();
        unsafe { (api().unwrap().observe_property)(self.0, id, n.as_ptr(), fmt) };
    }
    /// Olay işaretçisi bir sonraki `wait` çağrısına kadar geçerlidir.
    pub fn wait(&self, t: f64) -> &Event {
        unsafe { &*(api().unwrap().wait_event)(self.0, t) }
    }
    /// Belirli bir olay gelene kadar bekler (yalnızca arka plan işleri için).
    pub fn wait_for(&self, id: c_int, secs: f64) -> Result<(), String> {
        let t0 = std::time::Instant::now();
        while t0.elapsed().as_secs_f64() < secs {
            let e = self.wait(0.25);
            if e.id == EV_LOG {
                log_event(e);
            }
            if e.id == id && id != EV_END_FILE {
                return Ok(());
            }
            if e.id == EV_END_FILE {
                let ef = unsafe { &*(e.data as *const EventEndFile) };
                return if ef.reason == 4 { Err(err(ef.error)) } else if id == EV_END_FILE { Ok(()) } else { Err(tr("Dosya beklenmedik biçimde bitti", "The file ended unexpectedly").into()) };
            }
            if e.id == EV_SHUTDOWN {
                return if id == EV_END_FILE { Ok(()) } else { Err(tr("Video motoru kapandı", "The video engine closed").into()) };
            }
        }
        Err(tr("Zaman aşımı", "Timed out").into())
    }
}
pub fn log_event(e: &Event) {
    #[repr(C)]
    struct L {
        prefix: *const c_char,
        level: *const c_char,
        text: *const c_char,
    }
    unsafe {
        let l = &*(e.data as *const L);
        eprint!("[mpv/{}] {}", cstr(l.prefix), cstr(l.text));
    }
}
pub fn err(code: c_int) -> String {
    unsafe { cstr((api().unwrap().error_string)(code)) }
}

/// WIC ve diğer çözücülerin tanımadığı görüntüleri FFmpeg ile açar (JP2, PCX, SGI, DPX, XPM…).
pub fn decode_still(path: &Path) -> Result<Pix, String> {
    let m = Mpv::new(&[("vo", "null"), ("ao", "null"), ("aid", "no"), ("sid", "no"), ("pause", "yes"), ("hwdec", "no"), ("keep-open", "yes"), ("image-display-duration", "inf"), ("audio-display", "no"),
        // Görüntü sanılan bir liste ya da başvuru dosyası ağa bağlanamaz, devasa boyut söyleyen başlık bellek isteyemez.
        ("access-references", "no"), ("demuxer-lavf-o", "protocol_whitelist=[file]"), ("vd-lavc-o", &format!("max_pixels={}", crate::sinir::cap() / 8)),
    ])?;
    m.cmd(&["loadfile", &path.to_string_lossy()])?;
    m.wait_for(EV_PLAYBACK_RESTART, 15.0)?;
    grab(&m)
}
/// Oynatılan karenin piksellerini alır.
pub fn grab(m: &Mpv) -> Result<Pix, String> {
    let v = m.cmd_ret(&["screenshot-raw", "video", "bgra"]).or_else(|_| m.cmd_ret(&["screenshot-raw", "video"]))?;
    let (w, h, st) = (v.get("w").int() as usize, v.get("h").int() as usize, v.get("stride").int() as usize);
    let fmt = v.get("format").str().to_string();
    let Val::Bytes(b) = v.get("data") else { return Err(tr("Kare alınamadı", "The frame couldn't be captured").into()) };
    if w == 0 || h == 0 || st < w * 4 || b.len() < st * (h - 1) + w * 4 {
        return Err(tr("Kare alınamadı", "The frame couldn't be captured").into());
    }
    let mut out = crate::sinir::zeroed(crate::sinir::area(w as u64, h as u64, 4))?;
    let mut opaque = true;
    for y in 0..h {
        let (d, s) = (&mut out[y * w * 4..][..w * 4], &b[y * st..][..w * 4]);
        d.copy_from_slice(s);
        for p in d.chunks_exact_mut(4) {
            if fmt == "bgra" && p[3] != 255 {
                opaque = false;
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            } else {
                p[3] = 255;
            }
        }
    }
    Ok(Pix { w: w as u32, h: h as u32, data: out, opaque })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Conv {
    Mp4,
    Gif,
    Mp3,
    Lossless,
}
/// Video dönüştürme/kesme. Ayrı bir mpv örneğinde çalışır, oynatmayı etkilemez.
pub fn convert(src: &Path, dst: &Out, kind: Conv, range: Option<(f64, f64)>, height: u32, kbps: u32, progress: impl Fn(f32)) -> Result<PathBuf, String> {
    deliver(dst, |t| {
        let d = convert_to(src, t, kind, range, height, kbps, &progress)?;
        // Kayıpsız kesim anahtar karelerde bölünür; süresi istenenden biraz farklı olabilir.
        Ok(if kind == Conv::Lossless { d - 12.0 } else { d })
    })
}
/// Sonucu önce geçici dosyaya yazdırır; açılıp süresi doğrulanmadan hedefe konmaz. `run` beklenen süreyi döndürür (bilinmiyorsa 0).
fn deliver(dst: &Out, run: impl FnOnce(&Path) -> Result<f64, String>) -> Result<PathBuf, String> {
    let tmp = dst.temp();
    let want = run(&tmp.0)?;
    if crate::guvenli::stopped() {
        return Err(crate::guvenli::STOPPED.into());
    }
    check_output(&tmp.0)?;
    let got = length(&tmp.0).map_err(|_| tr("Çıktı dosyası bozuk çıktı, kaydedilmedi. Diskte yer olduğundan emin olun.", "The output file was damaged and wasn't saved. Make sure there is enough disk space.").to_string())?;
    if want.is_finite() && got + 1.0 + want * 0.02 < want {
        return Err(trf!("Çıktı eksik kaldı ({} yerine {}), kaydedilmedi. Kaynak dosya yarım olabilir ya da diskte yer kalmamıştır.", "The output is incomplete (expected {}, got {}) and wasn't saved. The source file may be cut short, or the disk may be full.", crate::util::fmt_time(want), crate::util::fmt_time(got)));
    }
    dst.put(tmp).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))
}
fn convert_to(src: &Path, dst: &Path, kind: Conv, range: Option<(f64, f64)>, height: u32, kbps: u32, progress: &dyn Fn(f32)) -> Result<f64, String> {
    let (s, d) = (src.to_string_lossy().into_owned(), dst.to_string_lossy().into_owned());
    if kind == Conv::Lossless {
        let (a, b) = range.ok_or(tr("Önce A ve B noktalarını işaretleyin", "Mark points A and B first"))?;
        // Paketler yeniden kodlanmadan aralığın önbelleği dosyaya yazılır.
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let ra = format!("{:.0}", (b - a) + 30.0);
        // Gömülü kapak video akışı sayılır; ses kapsayıcılarına yazılamaz, etiketlerle ayrıca taşınır.
        let vid = if crate::formats::kind_of(dst) == crate::formats::Kind::Audio { "no" } else { "auto" };
        let m = Mpv::new(&[
            ("vid", vid), ("vo", "null"), ("ao", "null"), ("pause", "yes"), ("cache", "yes"), ("cache-on-disk", "yes"), ("demuxer-cache-dir", &tmp), ("demuxer-max-bytes", "16GiB"),
            ("demuxer-max-back-bytes", "1GiB"), ("demuxer-readahead-secs", &ra), ("cache-secs", &ra), ("hwdec", "no"), ("start", &format!("{a:.3}")),
        ])?;
        m.cmd(&["loadfile", &s])?;
        m.wait_for(EV_PLAYBACK_RESTART, 20.0)?;
        let t0 = std::time::Instant::now();
        loop {
            let end = m.get("demuxer-cache-time").num();
            let done = m.get("demuxer-cache-idle").flag();
            progress((((end - a) / (b - a)) as f32).clamp(0.0, 0.95));
            if end >= b || done && t0.elapsed().as_secs() > 1 {
                break;
            }
            if t0.elapsed().as_secs() > 600 {
                return Err(tr("Aralık okunamadı", "The range couldn't be read").into());
            }
            if crate::guvenli::stopped() {
                return Err(crate::guvenli::STOPPED.into());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
            while m.wait(0.0).id != EV_NONE {}
        }
        m.cmd(&["dump-cache", &format!("{a:.3}"), &format!("{b:.3}"), &d])?;
        return Ok(b - a);
    }
    let mut o: Vec<(&str, String)> = vec![("o", d), ("hwdec", "no".into()), ("sid", "no".into())];
    match kind {
        Conv::Mp4 => o.extend([("of", "mp4".into()), ("ovc", "h264_mf".into()), ("ovcopts", format!("b={kbps}k")), ("oac", "aac".into()), ("oacopts", "b=192k".into()), ("vf", if height > 0 { format!("lavfi=[scale=-2:{height}:flags=lanczos,format=nv12]") } else { "lavfi=[scale=trunc(iw/2)*2:trunc(ih/2)*2,format=nv12]".into() })]),
        Conv::Gif => o.extend([
            ("of", "gif".into()), ("ovc", "gif".into()), ("aid", "no".into()),
            ("vf", "lavfi=[fps=15,scale='min(640,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4]".into()),
        ]),
        Conv::Mp3 => o.extend([("of", "mp3".into()), ("vid", "no".into()), ("oac", "libmp3lame".into()), ("oacopts", "b=256k".into())]),
        Conv::Lossless => unreachable!(),
    }
    if let Some((a, b)) = range {
        o.push(("start", format!("{a:.3}")));
        o.push(("end", format!("{b:.3}")));
    }
    match encode_run(&o, src, range, progress) {
        // Windows'un kodlayıcısı kare hızı bilinmeyen (ekran kaydı, WebM) ve 144'ün üstündeki videoları reddeder: saniyede 60 kareye sabitlenir.
        Err(_) if kind == Conv::Mp4 && !crate::guvenli::stopped() => {
            for (k, v) in &mut o {
                if *k == "vf" {
                    *v = v.replacen("lavfi=[", "lavfi=[fps=60,", 1);
                }
            }
            encode_run(&o, src, range, progress)
        }
        r => r,
    }
}
fn check_output(p: &Path) -> Result<(), String> {
    match std::fs::metadata(p) {
        Ok(m) if m.len() > 0 => Ok(()),
        _ => Err(tr("Çıktı dosyası oluşturulamadı", "The output file couldn't be created").into()),
    }
}

// ---------------------------------------------------------------- ses araçları
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Aud {
    Mp3,
    M4a,
    Opus,
    Ogg,
    Flac,
    Alac,
    Wav,
}
impl Aud {
    pub fn ext(self) -> &'static str {
        match self {
            Aud::Mp3 => "mp3",
            Aud::M4a | Aud::Alac => "m4a",
            Aud::Opus => "opus",
            Aud::Ogg => "ogg",
            Aud::Flac => "flac",
            Aud::Wav => "wav",
        }
    }
    pub fn lossless(self) -> bool {
        matches!(self, Aud::Flac | Aud::Alac | Aud::Wav)
    }
}
/// Dönüştürürken uygulanacak işlemler.
#[derive(Clone, Copy, Debug, Default)]
pub struct AudFx {
    pub range: Option<(f64, f64)>,
    /// Baştan ve sondan yumuşak geçiş (sn).
    pub fade: f64,
    /// Ses düzeyini −14 LUFS'a getir.
    pub level: bool,
    pub mono: bool,
}
/// Kodlama işini bitene kadar yürütür; çıktının beklenen süresini döndürür.
fn encode_run(o: &[(&str, String)], src: &Path, span: Option<(f64, f64)>, progress: &dyn Fn(f32)) -> Result<f64, String> {
    let ov: Vec<(&str, &str)> = o.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let m = Mpv::new(&ov)?;
    m.cmd(&["loadfile", &src.to_string_lossy()])?;
    let mut dur = 0.0;
    loop {
        if crate::guvenli::stopped() {
            return Err(crate::guvenli::STOPPED.into());
        }
        let e = m.wait(0.1);
        match e.id {
            EV_LOG => log_event(e),
            EV_END_FILE => {
                let ef = unsafe { &*(e.data as *const EventEndFile) };
                // Değişken düşerken mpv kapanır ve dosyanın sonu yazılır.
                return if ef.reason == 4 { Err(err(ef.error)) } else { Ok(span.map_or(dur, |s| if dur > 0.0 { s.1.min(dur) - s.0 } else { s.1 - s.0 })) };
            }
            EV_SHUTDOWN => return Err(tr("Video motoru beklenmedik biçimde durdu", "The video engine stopped unexpectedly").into()),
            _ => {}
        }
        dur = m.get("duration").num().max(dur);
        let (a, b) = span.unwrap_or((0.0, dur));
        if b > a {
            progress((((m.get("time-pos").num() - a) / (b - a)) as f32).clamp(0.0, 1.0));
        }
    }
}
/// Dosyanın süresi; açılamıyorsa hata.
fn length(p: &Path) -> Result<f64, String> {
    let m = Mpv::new(&[("vid", if crate::formats::kind_of(p) == crate::formats::Kind::Audio { "no" } else { "auto" }), ("vo", "null"), ("hwdec", "no"), ("sid", "no"), ("ao", "null"), ("pause", "yes")])?;
    m.cmd(&["loadfile", &p.to_string_lossy()])?;
    m.wait_for(EV_PLAYBACK_RESTART, 10.0)?;
    Ok(m.get("duration").num())
}
/// Aralığı yeniden kodlamadan ayırır. Sonuç açılıp süresi denetlenmeden hedefe konmaz.
pub fn cut_audio(src: &Path, dst: &Out, range: (f64, f64), progress: impl Fn(f32)) -> Result<PathBuf, String> {
    let tmp = dst.temp();
    let r = convert_to(src, &tmp.0, Conv::Lossless, Some(range), 0, 0, &progress).and_then(|want| match length(&tmp.0) {
        Ok(d) if (d - want).abs() < 1.0 + want * 0.02 => Ok(()),
        _ => Err(String::new()),
    });
    if crate::guvenli::stopped() {
        return Err(crate::guvenli::STOPPED.into());
    }
    r.map_err(|_| tr("Bu ses türü yeniden kodlamadan kesilemiyor. Dönüştür bölümü aynı aralığı kaydedebilir.", "This audio type can't be cut without re-encoding. The Convert section can save the same range.").to_string())?;
    dst.put(tmp).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))
}
/// Ham tek kanallı 16 bit örnekler (dalga biçimi ve tayf için).
pub fn pcm(src: &Path, dst: &Path, hz: u32) -> Result<(), String> {
    let o = [("o", dst.to_string_lossy().into_owned()), ("of", "s16le".into()), ("oac", "pcm_s16le".into()), ("vid", "no".into()), ("sid", "no".into()), ("audio-samplerate", hz.to_string()), ("audio-channels", "mono".into())];
    encode_run(&o, src, None, &|_| {})?;
    check_output(dst)
}
/// EBU R128 ölçümü: (LUFS, tepe dBTP, değişim aralığı LU).
pub fn loudness(src: &Path, progress: &dyn Fn(f32)) -> Result<(f64, f64, f64), String> {
    let m = Mpv::new(&[("vid", "no"), ("sid", "no"), ("ao", "null"), ("ao-null-untimed", "yes"), ("keep-open", "yes"), ("af", "@olc:lavfi=[ebur128=peak=true:metadata=1]")])?;
    m.cmd(&["loadfile", &src.to_string_lossy()])?;
    m.wait_for(EV_PLAYBACK_RESTART, 20.0)?;
    let t0 = std::time::Instant::now();
    while !m.get("eof-reached").flag() {
        if crate::guvenli::stopped() {
            return Err(crate::guvenli::STOPPED.into());
        }
        if m.wait(0.05).id == EV_SHUTDOWN || t0.elapsed().as_secs() > 900 {
            return Err(tr("Ses ölçülemedi", "The loudness couldn't be measured").into());
        }
        progress((m.get("percent-pos").num() / 100.0) as f32);
    }
    let v = m.get("af-metadata/olc");
    let g = |k: &str| v.get(k).str().parse::<f64>().ok().filter(|v| v.is_finite());
    let pk = ["lavfi.r128.true_peak", "lavfi.r128.true_peaks_ch0", "lavfi.r128.true_peaks_ch1"].iter().filter_map(|k| g(k)).fold(f64::NEG_INFINITY, f64::max);
    match g("lavfi.r128.I") {
        // Süzgeç tepe değerini doğrusal (0–1) verir.
        Some(i) if i > -69.0 => Ok((i, if pk > 0.0 { 20.0 * pk.log10() } else { 0.0 }, g("lavfi.r128.LRA").unwrap_or(0.0))),
        _ => Err(tr("Dosya sessiz ya da ölçülemeyecek kadar kısa", "The file is silent or too short to measure").into()),
    }
}
pub fn convert_audio(src: &Path, dst: &Out, k: Aud, kbps: u32, fx: AudFx, dur: f64, progress: &dyn Fn(f32)) -> Result<PathBuf, String> {
    deliver(dst, |t| {
        let d = convert_audio_to(src, t, k, kbps, fx, dur, progress)?;
        // Etiketi yazılamayan türlerde dönüştürme yine de geçerlidir.
        let _ = check_output(t).and_then(|_| crate::audio::copy_tags(src, t, fx.range));
        Ok(d)
    })
}
fn convert_audio_to(src: &Path, dst: &Path, k: Aud, kbps: u32, fx: AudFx, dur: f64, progress: &dyn Fn(f32)) -> Result<f64, String> {
    let mut o: Vec<(&str, String)> = vec![("o", dst.to_string_lossy().into_owned()), ("vid", "no".into()), ("sid", "no".into())];
    let (of, ac) = match k {
        Aud::Mp3 => ("mp3", "libmp3lame"),
        Aud::M4a => ("ipod", "aac"),
        Aud::Alac => ("ipod", "alac"),
        Aud::Opus => ("opus", "libopus"),
        Aud::Ogg => ("ogg", "libvorbis"),
        Aud::Flac => ("flac", "flac"),
        Aud::Wav => ("wav", "pcm_s16le"),
    };
    o.push(("of", of.into()));
    o.push(("oac", ac.into()));
    if !k.lossless() {
        o.push(("oacopts", format!("b={}k", kbps.clamp(32, 510))));
    }
    if k == Aud::Opus {
        o.push(("audio-samplerate", "48000".into()));
    }
    let (a, b) = fx.range.unwrap_or((0.0, dur));
    let mut f = vec![];
    if fx.mono {
        f.push("pan=mono|c0=0.5*c0+0.5*c1".to_string());
    }
    if fx.level {
        let (i, tp, _) = loudness(src, &|p| progress(p * 0.4))?;
        // Doğrusal kazanç: parçanın kendi inişi çıkışı korunur, tepe −1 dBTP'yi geçmez.
        f.push(format!("volume={:.2}dB", (-14.0 - i).min(-1.0 - tp)));
    }
    if fx.fade > 0.0 && b > a {
        let d = fx.fade.min((b - a) / 2.0);
        f.push(format!("afade=t=in:st={a:.3}:d={d:.3}"));
        f.push(format!("afade=t=out:st={:.3}:d={d:.3}", b - d));
    }
    if !f.is_empty() {
        o.push(("af", format!("lavfi=[{}]", f.join(","))));
    }
    if let Some((a, b)) = fx.range {
        o.push(("start", format!("{a:.3}")));
        o.push(("end", format!("{b:.3}")));
    }
    let base = if fx.level { 0.4 } else { 0.0 };
    encode_run(&o, src, Some((a, b)).filter(|r| r.1 > r.0), &|p| progress(base + p * (1.0 - base)))
}
/// Süzgeç zincirini dosyaya uygular (sınama için).
#[cfg(feature = "arac")]
pub fn render_with(src: &Path, dst: &Path, af: &str) -> Result<(), String> {
    let o = [("o", dst.to_string_lossy().into_owned()), ("of", "wav".into()), ("oac", "pcm_s16le".into()), ("vid", "no".into()), ("audio-channels", "stereo".into()), ("af", af.into())];
    encode_run(&o, src, None, &|_| {}).map(|_| ())
}
