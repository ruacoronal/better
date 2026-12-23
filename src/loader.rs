//! Öncelikli iş kuyruğu ve arayüze mesaj kanalı.
use crate::dil::tr;
use crate::decode::{HdrPix, Info, Pix, Req};
use crate::gfx::Tex;
use crate::items::Item;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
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
    /// İstek, onu yapan işin numarası, sonuç.
    Image(Req, u64, Result<Loaded, String>),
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
    Song(PathBuf, Result<crate::audio::Song, String>),
    Wave(PathBuf, Result<crate::audio::Wave, String>),
    /// Müzik dosyalarının etiket özetleri.
    Index(std::collections::HashMap<PathBuf, crate::audio::Brief>),
    Edited(PathBuf, Result<String, String>),
    Loud(PathBuf, (f64, f64, f64)),
    Media(crate::smtc::Key),
    /// Düzenlemenin ön izlemesi.
    Look(Box<crate::studyo::Fresh>),
    /// Düzenlemenin kopyası kaydedildi.
    Kept(Box<crate::studyo::Kept>),
    /// Bulunan çekim tarihleri, okunan ve toplam dosya sayısı.
    Shots(crate::album::Shots, usize, usize),
    ShotsDone,
    Alike(Vec<crate::benzer::Group>),
    /// Taşıma, kopyalama ya da geri alma bitti.
    Did(crate::duzen::Did),
    /// Birlikte açılan dosyaların listesi hazır.
    Opened(Vec<crate::items::Item>),
    /// Ekranın renk profili.
    Profile(Option<Vec<u8>>),
    /// Güncelleme durumu; ikincisi günlük denetimden geldiyse true.
    Update(crate::guncel::State, bool),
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
    stop: Arc<AtomicBool>,
    f: Box<dyn FnOnce() + Send>,
}
#[derive(Default)]
struct Queue {
    wait: Vec<Job>,
    /// Şu an çalışanlar: sıra numarası, etiket, durdurma işareti.
    run: Vec<(u64, u64, Arc<AtomicBool>)>,
    seq: u64,
}
/// Ekrandaki görüntünün işleri bu önceliktedir ya da üstünde; kalanlar önceden yüklemedir.
pub const NOW: i32 = 100;
#[derive(Clone)]
pub struct Pool {
    q: Arc<(Mutex<Queue>, Condvar)>,
}
impl Pool {
    /// Görüntüleyicinin havuzu: ekrandaki görüntü için hep boş bir iş parçacığı kalır.
    pub fn images(cores: usize) -> Pool {
        Pool::new(cores.saturating_sub(1).clamp(2, 6), true)
    }
    /// `express`: yalnızca ekrandaki görüntüye ayrılmış bir iş parçacığı daha açılır, komşular onu bekletemez.
    pub fn new(threads: usize, express: bool) -> Pool {
        let p = Pool { q: Arc::new((Mutex::new(Queue::default()), Condvar::new())) };
        for i in 0..threads + express as usize {
            let (q, only) = (p.q.clone(), express && i == 0);
            std::thread::Builder::new()
                .stack_size(8 << 20) // iç içe SVG'ler için
                .spawn(move || loop {
                    let job = {
                        let mut g = q.0.lock().unwrap();
                        loop {
                            if let Some(i) = (0..g.wait.len()).filter(|i| !only || g.wait[*i].prio >= NOW).max_by_key(|i| (g.wait[*i].prio, std::cmp::Reverse(g.wait[*i].seq))) {
                                let j = g.wait.swap_remove(i);
                                g.run.push((j.seq, j.tag, j.stop.clone()));
                                break j;
                            }
                            g = q.1.wait(g).unwrap();
                        }
                    };
                    unsafe {
                        use windows::Win32::System::Threading::*;
                        let _ = SetThreadPriority(GetCurrentThread(), if job.prio >= NOW { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL });
                    }
                    // Bozuk bir dosya çözücüyü çökertse bile program çalışmaya devam eder.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::sinir::with(&job.stop, || crate::sinir::ahead(job.prio < NOW, job.f))));
                    q.0.lock().unwrap().run.retain(|r| r.0 != job.seq);
                })
                .unwrap();
        }
        p
    }
    pub fn push(&self, prio: i32, tag: u64, f: impl FnOnce() + Send + 'static) {
        let mut g = self.q.0.lock().unwrap();
        g.seq += 1;
        let seq = g.seq;
        g.wait.push(Job { prio, seq, tag, stop: Default::default(), f: Box::new(f) });
        self.q.1.notify_all(); // yalnız biri uyansa o, bu işi alamayan ayrılmış parçacık olabilir
    }
    /// Sırada bekleyen işi öne alır: komşu olarak istenen görüntü artık ekranda.
    pub fn raise(&self, tag: u64, prio: i32) {
        let mut g = self.q.0.lock().unwrap();
        for j in g.wait.iter_mut().filter(|j| j.tag == tag && j.prio < prio) {
            j.prio = prio;
        }
        self.q.1.notify_all();
    }
    /// Artık gerekmeyen işleri atar; çalışanlara ilk uygun yerde bırakmalarını söyler.
    pub fn retain(&self, keep: impl Fn(u64) -> bool) {
        let mut g = self.q.0.lock().unwrap();
        g.wait.retain(|j| keep(j.tag));
        for r in g.run.iter().filter(|r| !keep(r.1)) {
            r.2.store(true, Ordering::Relaxed);
        }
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
    let o = r.unwrap_or_else(|_| Err(tr("Bu dosya bozuk görünüyor, açılamadı.", "This file looks damaged and couldn't be opened.").into()))?;
    crate::sinir::check()?;
    let hist = crate::decode::histogram(&o.pix);
    let tex = crate::gfx::upload(&o.pix)?;
    Ok(Loaded { tex, pix: o.pix, hdr: o.hdr, info: o.info, hist, ms: t.elapsed().as_secs_f32() * 1000.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    /// Programın kurduğu havuzda da, işlemci sayısı ne olursa olsun.
    #[test]
    fn screen_image_starts_at_once_on_any_machine() {
        for cores in [1, 4, 16] {
            let p = Pool::images(cores);
            let (tx, rx) = channel();
            for i in 1..=12u64 {
                p.push(NOW - 10, i, || while crate::sinir::check().is_ok() { std::thread::sleep(Duration::from_millis(1)) });
            }
            std::thread::sleep(Duration::from_millis(30));
            p.push(NOW, 99, move || {
                let _ = tx.send(crate::sinir::is_ahead());
            });
            // Ekrandaki görüntü önceden yüklemenin dar bellek sınırına da takılmaz.
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(false), "{cores}");
            p.retain(|_| false);
        }
    }
    #[test]
    fn current_image_is_never_blocked_by_neighbours() {
        let p = Pool::new(2, true);
        let (tx, rx) = channel();
        // Bütün sıradan parçacıklar uzun süren komşularla dolu
        for i in 1..=6u64 {
            let tx = tx.clone();
            p.push(50, i, move || {
                while crate::sinir::check().is_ok() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let _ = tx.send(i);
            });
        }
        std::thread::sleep(Duration::from_millis(30));
        let t = tx.clone();
        p.push(NOW, 99, move || {
            let _ = t.send(99);
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(99));
        // Bekleyen komşu ekrana gelirse öne alınır
        p.raise(6, NOW);
        std::thread::sleep(Duration::from_millis(30));
        // Geçilenler: çalışan üçü durur, bekleyenler hiç başlamaz
        p.retain(|_| false);
        let mut v: Vec<u64> = std::iter::from_fn(|| rx.recv_timeout(Duration::from_millis(300)).ok()).collect();
        v.sort();
        assert_eq!(v, [1, 2, 6]);
    }
}
