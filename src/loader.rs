//! Öncelikli iş kuyruğu ve arayüze mesaj kanalı.
use crate::decode::{HdrPix, Info, Pix, Req};
use crate::gfx::Tex;
use crate::items::Item;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_MSG: u32 = WM_APP + 1;
pub const WM_MPV: u32 = WM_APP + 2;
pub static HWND_UI: AtomicIsize = AtomicIsize::new(0);
pub fn post(msg: u32) {
    let h = HWND_UI.load(Ordering::Acquire);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), msg, WPARAM(0), LPARAM(0));
        }
    }
}

pub struct Loaded {
    pub tex: Tex,
    pub pix: Arc<Pix>,
    pub hdr: Option<Arc<HdrPix>>,
    pub info: Info,
    pub hist: Box<[[f32; 256]; 3]>,
    pub ms: f32,
}
pub enum Msg {
    Image(Req, Result<Loaded, String>),
    Thumb(String, Result<Tex, String>),
    Exif(PathBuf, Vec<(String, String)>, Option<(f64, f64)>),
    Frame(u64, Pix, u32),
    FramesDone(u64, bool),
    Folder(PathBuf, Vec<Item>),
    FolderChanged,
    Library(crate::library::Library),
    Playlist(String, Result<crate::playlist::Playlist, String>),
    Player(Result<crate::mpv::Mpv, String>),
    Progress(u64, f32),
    /// Biten iş: başlık veya hata, oluşan dosya.
    Done(u64, Result<(String, Option<PathBuf>), String>),
    Hdr(Req, f32, Pix),
    Variants(String, Vec<crate::playlist::Variant>),
}
#[derive(Clone)]
pub struct Tx(pub Sender<Msg>);
impl Tx {
    pub fn send(&self, m: Msg) {
        if self.0.send(m).is_ok() {
            post(WM_MSG);
        }
    }
}

struct Job {
    prio: i32,
    seq: u64,
    tag: u64,
    f: Box<dyn FnOnce() + Send>,
}
#[derive(Clone)]
pub struct Pool {
    q: Arc<(Mutex<(Vec<Job>, u64)>, Condvar)>,
}
impl Pool {
    pub fn new(threads: usize, low: bool) -> Pool {
        let p = Pool { q: Arc::new((Mutex::new((vec![], 0)), Condvar::new())) };
        for _ in 0..threads {
            let q = p.q.clone();
            std::thread::Builder::new()
                .stack_size(8 << 20) // iç içe SVG'ler için
                .spawn(move || {
                    if low {
                        unsafe {
                            use windows::Win32::System::Threading::*;
                            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                        }
                    }
                    loop {
                        let job = {
                            let mut g = q.0.lock().unwrap();
                            loop {
                                if let Some(i) = (0..g.0.len()).max_by_key(|i| (g.0[*i].prio, std::cmp::Reverse(g.0[*i].seq))) {
                                    break g.0.swap_remove(i);
                                }
                                g = q.1.wait(g).unwrap();
                            }
                        };
                        // Bozuk bir dosya çözücüyü çökertse bile program çalışmaya devam eder.
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job.f));
                    }
                })
                .unwrap();
        }
        p
    }
    pub fn push(&self, prio: i32, tag: u64, f: impl FnOnce() + Send + 'static) {
        let mut g = self.q.0.lock().unwrap();
        g.1 += 1;
        let seq = g.1;
        g.0.push(Job { prio, seq, tag, f: Box::new(f) });
        self.q.1.notify_one();
    }
    /// Artık gerekmeyen, henüz başlamamış işleri atar.
    pub fn retain(&self, keep: impl Fn(u64) -> bool) {
        self.q.0.lock().unwrap().0.retain(|j| keep(j.tag));
    }
}
pub fn hash(v: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
pub fn load(rq: &Req) -> Result<Loaded, String> {
    let t = std::time::Instant::now();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::decode::decode(rq)));
    let o = r.unwrap_or_else(|_| Err("Bu dosya bozuk görünüyor, açılamadı.".into()))?;
    let hist = crate::decode::histogram(&o.pix);
    let tex = crate::gfx::upload(&o.pix)?;
    Ok(Loaded { tex, pix: o.pix, hdr: o.hdr, info: o.info, hist, ms: t.elapsed().as_secs_f32() * 1000.0 })
}
