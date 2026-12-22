//! libmpv'nin çalışma anında yüklenen ince sarmalayıcısı.
//! DLL yalnızca ilk video/ses açıldığında yüklenir; böylece fotoğraf açılışı hiç yavaşlamaz.
use crate::decode::Pix;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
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
pub const EV_CMD_REPLY: c_int = 5;
pub const EV_START_FILE: c_int = 6;
pub const EV_END_FILE: c_int = 7;
pub const EV_FILE_LOADED: c_int = 8;
pub const EV_VIDEO_RECONFIG: c_int = 17;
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
        let a = api().ok_or("libmpv-2.dll program klasöründe bulunamadı")?;
        unsafe {
            let h = (a.create)();
            if h.is_null() {
                return Err("Video motoru başlatılamadı".into());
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
    pub fn cmd_async(&self, id: u64, args: &[&str]) {
        with_args(args, |p| unsafe { (api().unwrap().command_async)(self.0, id, p) });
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
                return if ef.reason == 4 { Err(err(ef.error)) } else if id == EV_END_FILE { Ok(()) } else { Err("Dosya beklenmedik biçimde bitti".into()) };
            }
            if e.id == EV_SHUTDOWN {
                return if id == EV_END_FILE { Ok(()) } else { Err("Video motoru kapandı".into()) };
            }
        }
        Err("Zaman aşımı".into())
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
pub fn available() -> bool {
    api().is_some()
}

/// WIC ve diğer çözücülerin tanımadığı görüntüleri FFmpeg ile açar (JP2, PCX, SGI, DPX, XPM…).
pub fn decode_still(path: &Path) -> Result<Pix, String> {
    let m = Mpv::new(&[("vo", "null"), ("ao", "null"), ("aid", "no"), ("sid", "no"), ("pause", "yes"), ("hwdec", "no"), ("keep-open", "yes"), ("image-display-duration", "inf"), ("audio-display", "no")])?;
    m.cmd(&["loadfile", &path.to_string_lossy()])?;
    m.wait_for(EV_PLAYBACK_RESTART, 15.0)?;
    grab(&m)
}
/// Oynatılan karenin piksellerini alır.
pub fn grab(m: &Mpv) -> Result<Pix, String> {
    let v = m.cmd_ret(&["screenshot-raw", "video", "bgra"]).or_else(|_| m.cmd_ret(&["screenshot-raw", "video"]))?;
    let (w, h, st) = (v.get("w").int() as usize, v.get("h").int() as usize, v.get("stride").int() as usize);
    let fmt = v.get("format").str().to_string();
    let Val::Bytes(b) = v.get("data") else { return Err("Kare alınamadı".into()) };
    if w == 0 || h == 0 || st < w * 4 || b.len() < st * (h - 1) + w * 4 {
        return Err("Kare alınamadı".into());
    }
    let mut out = vec![0u8; w * h * 4];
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
pub fn convert(src: &Path, dst: &Path, kind: Conv, range: Option<(f64, f64)>, height: u32, kbps: u32, progress: impl Fn(f32)) -> Result<(), String> {
    let (s, d) = (src.to_string_lossy().into_owned(), dst.to_string_lossy().into_owned());
    if kind == Conv::Lossless {
        let (a, b) = range.ok_or("Önce A ve B noktalarını işaretleyin")?;
        // Paketler yeniden kodlanmadan aralığın önbelleği dosyaya yazılır.
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let ra = format!("{:.0}", (b - a) + 30.0);
        let m = Mpv::new(&[
            ("vo", "null"), ("ao", "null"), ("pause", "yes"), ("cache", "yes"), ("cache-on-disk", "yes"), ("demuxer-cache-dir", &tmp), ("demuxer-max-bytes", "16GiB"),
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
                return Err("Aralık okunamadı".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
            while m.wait(0.0).id != EV_NONE {}
        }
        m.cmd(&["dump-cache", &format!("{a:.3}"), &format!("{b:.3}"), &d])?;
        return check_output(dst);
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
    let ov: Vec<(&str, &str)> = o.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let m = Mpv::new(&ov)?;
    m.cmd(&["loadfile", &s])?;
    loop {
        let e = m.wait(0.2);
        match e.id {
            EV_LOG => log_event(e),
            EV_END_FILE => {
                let ef = unsafe { &*(e.data as *const EventEndFile) };
                if ef.reason == 4 {
                    return Err(err(ef.error));
                }
                break;
            }
            EV_SHUTDOWN => break,
            _ => {}
        }
        let (mut a, mut b) = (0.0, m.get("duration").num());
        if let Some(r) = range {
            (a, b) = r;
        }
        if b > a {
            progress((((m.get("time-pos").num() - a) / (b - a)) as f32).clamp(0.0, 1.0));
        }
    }
    drop(m); // kapanışta dosya sonu yazılır
    check_output(dst)
}
fn check_output(p: &Path) -> Result<(), String> {
    match std::fs::metadata(p) {
        Ok(m) if m.len() > 0 => Ok(()),
        _ => Err("Çıktı dosyası oluşturulamadı".into()),
    }
}
