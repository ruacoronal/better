//! Uygulama durumu ve komutlar. Çizim: `ui.rs` (görüntüleyici) ve `home.rs` (medya merkezi).
use crate::decode::{HdrPix, Info, Pix, Req};
use crate::export::{self, Adjust, Fmt};
use crate::formats::Kind;
use crate::gfx::*;
use crate::home::Home;
use crate::items::*;
use crate::library::Store;
use crate::loader::*;
use crate::mpv::Conv;
use crate::player::{Ev, Player};
use crate::shell;
use crate::util::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tab {
    Info,
    Edit,
    Tools,
    Subs,
    Picture,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sl {
    Exposure,
    Contrast,
    Saturation,
    Temp,
    Quality,
    HdrEv,
    Seek,
    Volume,
    SubSize,
    SubPos,
    SubDelay,
    SubOutline,
    AudioDelay,
    Page,
    VBright,
    VContrast,
    VSat,
    VGamma,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Menu {
    More,
    Context,
    Quality,
    Subs,
    Audio,
    Speed,
    Chapters,
    Sort,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tool {
    Strip,
    Under(u32),
    Trim,
    Ico,
    SvgPng(u32),
    SvgCopy,
    FitWidth,
    GoTo,
    Unlock,
    PagesAll,
    Page(i32),
    PageSet(u32),
    FrameSave,
    FramesAll,
    AnimPlay,
    AnimStep(i32),
    AnimSpeed(u32),
    AnimMp4,
    Develop(bool),
    RawJpeg,
    Layer(Option<usize>),
    LayerSave,
    Bg(u8),
    Quick(Fmt),
    Pick,
    Wallpaper,
    Print,
    OpenWith,
    Reveal,
    CopyPath,
    Map,
}
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Act {
    /// Tıklamayı yutan yüzey.
    Block,
    Canvas,
    Caption,
    Min,
    Max,
    Close,
    Open,
    OpenUrl,
    UrlGo,
    UrlCancel,
    AddFolder,
    /// Eklenen kitaplık klasörünü listeden çıkarır (diskteki klasöre dokunmaz).
    DropDir(usize),
    Rescan,
    ClearSeen,
    Settings,
    Paste,
    Copy,
    Next,
    Prev,
    Goto(usize),
    Home,
    Browse,
    Back,
    Zoom(i32),
    Fit,
    Actual,
    Rot(i32),
    Flip(bool),
    ResetEdit,
    SaveRot,
    Panel(Tab),
    ClosePanel,
    StripBar,
    Full,
    Slideshow,
    Delete,
    Crop,
    CropRatio(u8),
    CropSave,
    Slide(Sl),
    SlReset(Sl),
    ExFmt(Fmt),
    ExScale(u32),
    Export,
    Tool(Tool),
    Menu(Menu),
    CloseMenu,
    SortBy(Sort),
    Theme(u8),
    Register,
    Help,
    Play,
    Skip(i32),
    Mute,
    Track(&'static str, i64),
    SubLoad,
    Set(&'static str, i32),
    Speed(i32),
    Loop,
    AbSet(u8),
    Step(i32),
    Shot,
    Conv(Conv, i32, i32),
    VRot,
    Chapter(i64),
    SaveList,
    HomeTab(usize),
    Card(usize, usize),
    Search,
    Group(usize),
    Pick(usize),
    /// Bildirimdeki dosyayı klasöründe gösterir.
    ShowFile,
    CardOpen,
    /// Öne çıkan kartta gösterilen öğe.
    Feature(usize),
    /// Yayın kalitesi (bit hızı, 0: en yüksek).
    Rate(i64),
    Forget,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    View,
    Home,
    Browse,
}
/// Metin penceresinin türü.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Url,
    Password,
    Page,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    None,
    Folder(PathBuf),
    List(String),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CKey {
    pub path: PathBuf,
    pub page: u32,
    pub develop: bool,
    pub layer: Option<usize>,
}
impl CKey {
    fn of(r: &Req) -> CKey {
        CKey { path: r.path.clone(), page: r.page, develop: r.develop, layer: r.layer }
    }
}
pub struct Ready {
    pub img: Img,
    pub pix: Arc<Pix>,
    pub hdr: Option<Arc<HdrPix>>,
    pub info: Info,
    pub hist: Box<[[f32; 256]; 3]>,
    pub ms: f32,
}
#[derive(Default)]
pub struct Entry {
    pub prev: Option<Ready>,
    pub full: Option<Ready>,
    pub err: Option<String>,
    used: u64,
}
impl Entry {
    pub fn best(&self) -> Option<&Ready> {
        self.full.as_ref().or(self.prev.as_ref())
    }
    fn bytes(&self) -> usize {
        [&self.prev, &self.full].iter().filter_map(|r| r.as_ref()).map(|r| r.pix.data.len() * 2 + r.hdr.as_ref().map_or(0, |h| h.data.len() * 4)).sum()
    }
}
#[derive(Clone, Copy)]
pub struct View {
    /// Fiziksel piksel / görüntü pikseli.
    pub z: f32,
    pub tz: f32,
    /// Görüş alanının ortasına denk gelen görüntü noktası.
    pub c: (f32, f32),
    pub fit: bool,
    anchor: Option<(f32, f32, f32, f32)>,
    pub rot: u8,
    pub fh: bool,
    pub fv: bool,
    snap: bool,
}
impl View {
    /// Alan değişirken sığdırılmış görüntü gecikmeden uyar.
    pub fn snap_if_fit(&mut self) {
        self.snap |= self.fit;
    }
}
impl Default for View {
    fn default() -> Self {
        View { z: 1.0, tz: 1.0, c: (0.0, 0.0), fit: true, anchor: None, rot: 0, fh: false, fv: false, snap: true }
    }
}
pub struct Anim {
    gen: u64,
    pub frames: Vec<(Pix, u32)>,
    pub done: bool,
    pub cur: usize,
    pub img: Option<Img>,
    pub on: bool,
    pub speed: u32,
    next: Instant,
    pub shrunk: bool,
    bytes: usize,
}
pub enum Thumb {
    Wait,
    Fail,
    Ok(Img, u64),
}
pub struct Crop {
    /// Görüntü pikseli cinsinden (döndürülmüş görünümde).
    pub r: R,
    pub ratio: u8,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    None,
    Pan { at: (f32, f32), c: (f32, f32), moved: bool },
    Slide(Sl, R),
    Crop { edge: u8, at: (f32, f32), r0: (f32, f32, f32, f32) },
}
#[derive(Default, Clone)]
pub struct Field {
    pub text: String,
    pub caret: usize,
    pub all: bool,
}
impl Field {
    fn clamp(&self) -> usize {
        self.text.char_indices().nth(self.caret).map_or(self.text.len(), |c| c.0)
    }
    pub fn insert(&mut self, s: &str) {
        if std::mem::take(&mut self.all) {
            self.text.clear();
            self.caret = 0;
        }
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let at = self.clamp();
        self.text.insert_str(at, &s);
        self.caret += s.chars().count();
    }
    pub fn key(&mut self, vk: u16) -> bool {
        let n = self.text.chars().count();
        let del = matches!(vk, 0x08 | 0x2E);
        if self.all && del {
            *self = Field::default();
            return true;
        }
        match vk {
            0x08 if self.caret > 0 => {
                self.caret -= 1;
                let at = self.clamp();
                self.text.remove(at);
            }
            0x2E if self.caret < n => {
                let at = self.clamp();
                self.text.remove(at);
            }
            0x25 => self.caret = self.caret.saturating_sub(1),
            0x27 => self.caret = (self.caret + 1).min(n),
            0x24 => self.caret = 0,
            0x23 => self.caret = n,
            _ => return del,
        }
        self.all = false;
        true
    }
}
pub struct Hot {
    pub r: R,
    pub act: Act,
    pub tip: String,
}
pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub bad: bool,
    pub file: Option<PathBuf>,
}
pub struct JobUi {
    pub id: u64,
    pub title: String,
    pub p: f32,
}

pub struct App {
    pub hwnd: HWND,
    pub g: Gfx,
    pub tx: Tx,
    pub rx: Receiver<Msg>,
    pub pool: Pool,
    pub bg: Pool,
    pub st: Settings,
    pub store: Store,
    pub screen: Screen,
    pub from: Screen,
    pub items: Vec<Item>,
    pub idx: usize,
    pub dir: i32,
    pub source: Source,
    pub sort: Sort,
    pub cache: HashMap<CKey, Entry>,
    pending: HashSet<Req>,
    tick: u64,
    pub mon: (u32, u32),
    pub v: View,
    pub adj: Adjust,
    pub ev: f32,
    ev_tex: Option<(CKey, f32, Img)>,
    ev_busy: bool,
    pub page: u32,
    pub develop: bool,
    pub layer: Option<usize>,
    pub anim: Option<Anim>,
    gen: u64,
    pub meta: Option<(PathBuf, Vec<(String, String)>, Option<(f64, f64)>)>,
    meta_req: Option<PathBuf>,
    pub p: Player,
    pub video: bool,
    pub shown: bool,
    pub buffering: Instant,
    last_mark: Instant,
    pub thumbs: HashMap<String, Thumb>,
    pub want: HashSet<String>,
    pub last_want: HashSet<String>,
    // arayüz
    pub hot: Vec<Hot>,
    pub mouse: (f32, f32),
    pub inside: bool,
    pub press: Option<Act>,
    pub drag: Drag,
    pub fx: HashMap<u64, f32>,
    pub dt: f32,
    pub busy: bool,
    pub chrome: f32,
    pub moved: Instant,
    pub panel: Option<Tab>,
    pub last_tab: Tab,
    pub panel_a: f32,
    pub panel_y: f32,
    pub panel_h: f32,
    pub menu: Option<(Menu, f32, f32)>,
    pub menu_sel: i32,
    pub toast: Option<Toast>,
    pub jobs: Vec<JobUi>,
    pub url: Option<Field>,
    /// Metin penceresinin ne için açıldığı.
    pub ask_for: Ask,
    // belge kaydırma: kalan yol (sayfa pikseli), biriken tekerlek, son sayfa geçişi
    glide: f32,
    acc: f32,
    turned: Instant,
    pub help: bool,
    pub crop: Option<Crop>,
    pub picking: bool,
    pub strip: bool,
    pub strip_x: f32,
    pub full: bool,
    pub zoomed: bool,
    pub slideshow: Option<Instant>,
    pub ex_fmt: Fmt,
    pub ex_scale: u32,
    pub ex_q: f32,
    pub home: Home,
    pub hover_at: Instant,
    pub hover: Option<Act>,
    pub vol: f32,
    pub active: bool,
    pub quit: bool,
    pub want_min: bool,
    pub want_max: bool,
    pub want_full: bool,
    pub minimized: bool,
    pub sys_dark: bool,
    watch: Arc<std::sync::atomic::AtomicU64>,
}
pub const TOP: f32 = 52.0;
pub const STRIP: f32 = 66.0;
pub const PANEL: f32 = 316.0;
const BUDGET: usize = 1100 << 20;

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(hwnd: HWND, g: Gfx, tx: Tx, rx: Receiver<Msg>, pool: Pool, st: Settings, mon: (u32, u32)) -> App {
        let now = Instant::now();
        let dir = st.path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let sort = [Sort::Name, Sort::Date, Sort::Size][(st.num("siralama", 0.0) as usize).min(2)];
        App {
            hwnd, g, tx, rx, pool,
            bg: Pool::new(3, true),
            store: Store::load(&dir),
            screen: Screen::View,
            from: Screen::View,
            items: vec![],
            idx: 0,
            dir: 1,
            source: Source::None,
            sort,
            cache: HashMap::new(),
            pending: HashSet::new(),
            tick: 0,
            mon,
            v: View::default(),
            adj: Adjust::default(),
            ev: 0.0,
            ev_tex: None,
            ev_busy: false,
            page: u32::MAX,
            develop: false,
            layer: None,
            anim: None,
            gen: 0,
            meta: None,
            meta_req: None,
            p: Player::default(),
            video: false,
            shown: false,
            buffering: now,
            last_mark: now,
            thumbs: HashMap::new(),
            want: HashSet::new(),
            last_want: HashSet::new(),
            hot: vec![],
            mouse: (-1.0, -1.0),
            inside: false,
            press: None,
            drag: Drag::None,
            fx: HashMap::new(),
            dt: 0.0,
            busy: false,
            chrome: 1.0,
            moved: now,
            panel: None,
            last_tab: Tab::Info,
            panel_a: 0.0,
            panel_y: 0.0,
            panel_h: 0.0,
            menu: None,
            menu_sel: -1,
            toast: None,
            jobs: vec![],
            url: None,
            help: false,
            crop: None,
            picking: false,
            strip: st.num("serit", 1.0) > 0.0,
            strip_x: 0.0,
            full: false,
            zoomed: false,
            slideshow: None,
            ask_for: Ask::Url,
            glide: 0.0,
            acc: 0.0,
            turned: Instant::now(),
            ex_fmt: Fmt::Jpeg,
            ex_scale: 100,
            ex_q: 0.92,
            home: Home::default(),
            hover_at: now,
            hover: None,
            vol: st.num("ses", 100.0) as f32,
            active: true,
            quit: false,
            want_min: false,
            want_max: false,
            want_full: false,
            minimized: false,
            sys_dark: shell::system_dark(),
            watch: Default::default(),
            st,
        }
    }

    // ---------------------------------------------------------------- durum sorguları
    pub fn item(&self) -> Option<&Item> {
        self.items.get(self.idx)
    }
    pub fn kind(&self) -> Kind {
        self.item().map_or(Kind::Unknown, |i| i.kind)
    }
    pub fn ckey(&self) -> Option<CKey> {
        let i = self.item()?;
        Some(CKey { path: i.path.clone(), page: self.page, develop: self.develop, layer: self.layer })
    }
    pub fn entry(&self) -> Option<&Entry> {
        self.cache.get(&self.ckey()?)
    }
    pub fn cur(&self) -> Option<&Ready> {
        self.entry()?.best()
    }
    /// Ekrandaki yönüyle görüntü ölçüsü.
    pub fn dims(&self) -> Option<(f32, f32)> {
        let n = self.cur()?.info.nat;
        Some(if self.v.rot % 2 == 1 { (n.1 as f32, n.0 as f32) } else { (n.0 as f32, n.1 as f32) })
    }
    pub fn strip_on(&self) -> bool {
        self.strip && !self.video && self.strip_n().0 > 1 && self.crop.is_none() && self.g.size().1 > 380.0
    }
    /// Görüntünün sığdırıldığı alan.
    pub fn area(&self) -> R {
        let (w, h) = self.g.size();
        let pw = self.panel_a * (PANEL + 12.0);
        if self.full {
            return r(0.0, 0.0, w - pw, h);
        }
        let b = if self.crop.is_some() { 84.0 } else if self.strip_on() { STRIP + 24.0 } else { 12.0 };
        r(12.0, TOP + 8.0, (w - 24.0 - pw).max(40.0), (h - TOP - 8.0 - b).max(40.0))
    }
    pub fn fit_z(&self) -> f32 {
        let (Some((w, h)), a) = (self.dims(), self.area()) else { return 1.0 };
        let z = (a.w * self.g.scale / w).min(a.h * self.g.scale / h);
        if self.kind().vector() || self.full && w * h > 90_000.0 { z } else { z.min(1.0) }
    }
    /// Görüntü pikseli → DIP.
    pub fn to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        let (a, k) = (self.area(), self.v.z / self.g.scale);
        (a.cx() + (x - self.v.c.0) * k, a.cy() + (y - self.v.c.1) * k)
    }
    pub fn to_image(&self, x: f32, y: f32) -> (f32, f32) {
        let (a, k) = (self.area(), self.v.z / self.g.scale);
        (self.v.c.0 + (x - a.cx()) / k, self.v.c.1 + (y - a.cy()) / k)
    }
    /// Doku pikseli → DIP dönüşümü (yön, ayna, ölçek, konum).
    pub fn img_matrix(&self, tw: f32, th: f32) -> Option<Matrix3x2> {
        let (dw, dh) = self.dims()?;
        let nat = self.cur()?.info.nat;
        let k = self.v.z / self.g.scale;
        let (sx, sy) = (nat.0 as f32 / tw * k, nat.1 as f32 / th * k);
        let (c, s) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][self.v.rot as usize & 3];
        let (fx, fy) = (if self.v.fh { -1.0 } else { 1.0 }, if self.v.fv { -1.0 } else { 1.0 });
        let m = [sx * c * fx, sx * s * fy, -sy * s * fx, sy * c * fy];
        let (mut ox, mut oy) = self.to_screen(dw / 2.0, dh / 2.0);
        // 1:1'de piksel ızgarasına oturt: bulanıklık olmaz.
        if (self.v.z - 1.0).abs() < 1e-3 {
            let g = self.g.scale;
            ox = ((ox - dw / 2.0 / g) * g).round() / g + dw / 2.0 / g;
            oy = ((oy - dh / 2.0 / g) * g).round() / g + dh / 2.0 / g;
        }
        Some(Matrix3x2 { M11: m[0], M12: m[1], M21: m[2], M22: m[3], M31: ox - (tw / 2.0 * m[0] + th / 2.0 * m[2]), M32: oy - (tw / 2.0 * m[1] + th / 2.0 * m[3]) })
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some(Toast { text: s.into(), until: Instant::now() + Duration::from_millis(2600), bad: false, file: None });
    }
    pub fn oops(&mut self, s: impl Into<String>) {
        self.toast = Some(Toast { text: s.into(), until: Instant::now() + Duration::from_millis(5200), bad: true, file: None });
    }

    // ---------------------------------------------------------------- açma ve gezinme
    pub fn open_path(&mut self, p: &Path) {
        let s = p.to_string_lossy().into_owned();
        if is_url(&s) {
            return self.open_url(&s);
        }
        let p = std::path::absolute(p).unwrap_or(p.to_path_buf());
        if p.is_dir() {
            let items = list_dir(&p, self.sort);
            if items.is_empty() {
                return self.oops("Bu klasörde gösterilebilecek dosya yok");
            }
            self.set_items(items, 0, Source::Folder(p));
            return self.browse();
        }
        let it = Item::file(&p);
        if it.kind == Kind::Playlist {
            return self.open_list(&s);
        }
        if crate::formats::SUBS.contains(&ext_of(&p).as_str()) && self.video {
            self.p.cmd(&["sub-add", &s, "select"]);
            return self.say(format!("Altyazı eklendi: {}", it.title));
        }
        let dir = p.parent().map(|d| d.to_path_buf());
        self.set_items(vec![it], 0, dir.clone().map_or(Source::None, Source::Folder));
        self.from = Screen::View;
        self.show(0);
        if let Some(d) = dir {
            self.relist(d);
        }
    }
    fn relist(&mut self, d: PathBuf) {
        let (tx, by) = (self.tx.clone(), self.sort);
        // Kendi iş parçacığında: yavaş ağ klasörleri görüntüyü bekletmesin.
        std::thread::spawn(move || {
            let v = list_dir(&d, by);
            tx.send(Msg::Folder(d, v));
        });
    }
    pub fn load_items(&mut self, v: Vec<Item>, i: usize, s: Source) {
        self.set_items(v, i, s)
    }
    fn set_items(&mut self, v: Vec<Item>, i: usize, s: Source) {
        use std::sync::atomic::Ordering::SeqCst;
        self.items = v;
        self.idx = i.min(self.items.len().saturating_sub(1));
        if self.source != s {
            let g = self.watch.fetch_add(1, SeqCst) + 1;
            if let Source::Folder(d) = &s {
                let (w, tx) = (self.watch.clone(), self.tx.clone());
                shell::watch(d, move || {
                    let ok = w.load(SeqCst) == g;
                    if ok {
                        tx.send(Msg::FolderChanged);
                    }
                    ok
                });
            }
        }
        self.source = s;
        self.home.reset_browse();
    }
    pub fn open_url(&mut self, u: &str) {
        let u = u.trim().to_string();
        let clean = u.split(['?', '#']).next().unwrap_or("").to_lowercase();
        if [".m3u", ".m3u8", ".pls", ".xspf"].iter().any(|e| clean.ends_with(e)) || clean.contains("get.php") {
            return self.open_list(&u);
        }
        let it = Item::from_url(&u);
        self.play_items(vec![it], 0, "Ağ yayını".into());
    }
    pub fn open_list(&mut self, src: &str) {
        self.say("Liste açılıyor…");
        let (tx, s) = (self.tx.clone(), src.to_string());
        std::thread::spawn(move || {
            let r = crate::playlist::open(&s);
            tx.send(Msg::Playlist(s, r));
        });
    }
    pub fn play_items(&mut self, v: Vec<Item>, i: usize, name: String) {
        self.from = if self.screen == Screen::View { self.from } else { self.screen };
        self.set_items(v, i, Source::List(name));
        self.show(i);
    }
    pub fn browse(&mut self) {
        self.leave_media();
        self.from = Screen::Browse;
        self.screen = Screen::Browse;
        self.home.reset_browse();
        self.home.sel = self.idx;
        self.menu = None;
        self.crop = None;
    }
    pub fn go_home(&mut self) {
        self.leave_media();
        self.screen = Screen::Home;
        self.from = Screen::Home;
        self.menu = None;
        self.crop = None;
        self.panel = None;
        self.scan_library();
        self.build_rows();
    }
    pub fn scan_library(&mut self) {
        if self.home.scanning {
            return;
        }
        self.home.again = false;
        self.home.scanning = true;
        let mut d = crate::library::roots();
        d.extend(self.store.dirs.iter().cloned());
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Library(crate::library::scan(&d))));
    }
    fn leave_media(&mut self) {
        if self.video {
            self.mark();
            self.p.stop();
            self.video = false;
            self.shown = false;
        }
        self.slideshow = None;
        self.anim = None;
    }
    fn mark(&mut self) {
        self.last_mark = Instant::now();
        if self.p.loaded && !self.p.key.is_empty() {
            let end = self.p.flag("eof-reached");
            let (pos, dur) = (self.p.num("time-pos"), self.p.num("duration"));
            let (k, t) = (self.p.key.clone(), self.p.title.clone());
            self.store.mark(&k, &t, if end { dur } else { pos }, dur);
        }
    }
    /// Verilen öğeyi gösterir ve komşularını önceden yükler.
    pub fn show(&mut self, i: usize) {
        if self.items.is_empty() {
            self.go_home();
            return;
        }
        let i = i.min(self.items.len() - 1);
        if i != self.idx {
            self.dir = if i > self.idx { 1 } else { -1 };
        }
        if self.video {
            self.mark();
        }
        self.idx = i;
        self.screen = Screen::View;
        self.v = View::default();
        self.adj = Adjust::default();
        (self.ev, self.page, self.develop, self.layer) = (0.0, if self.items[i].kind == Kind::Pdf { 0 } else { u32::MAX }, false, None);
        (self.glide, self.acc) = (0.0, 0.0);
        self.ev_tex = None;
        self.anim = None;
        self.crop = None;
        self.picking = false;
        self.menu = None;
        self.gen += 1;
        let it = self.items[i].clone();
        if it.kind.is_image() {
            if self.video {
                self.p.stop();
                self.video = false;
                self.shown = false;
            }
            if self.panel.is_some_and(|t| matches!(t, Tab::Subs | Tab::Picture)) {
                self.panel = Some(Tab::Info);
            }
            self.preload();
            self.after_image();
        } else {
            self.video = true;
            self.shown = false;
            self.buffering = Instant::now();
            if self.panel == Some(Tab::Edit) {
                self.panel = Some(Tab::Info);
            }
            let start = self.store.resume(&it.key());
            let px = self.g.px;
            self.p.start(&self.tx, px, &self.st);
            self.p.open(&it, start);
            if let Some(s) = start {
                self.say(format!("Kaldığınız yerden devam ediyor: {}", fmt_time(s)));
            }
        }
        if self.slideshow.is_some() {
            self.slideshow = Some(Instant::now() + Duration::from_secs_f64(self.st.num("slayt", 4.0)));
        }
    }
    pub fn step(&mut self, d: i32) {
        let n = self.items.len() as i32;
        if n < 2 {
            return;
        }
        let i = self.idx as i32 + d;
        // Uçlarda sessizce başa dönmek kafa karıştırır; kullanıcıya söyle.
        if i < 0 || i >= n {
            self.say(if i < 0 { "Son öğeye geçildi" } else { "Başa dönüldü" });
        }
        let i = i.rem_euclid(n) as usize;
        self.show(i);
        self.dir = d.signum();
    }
    fn req(&self, p: &Path) -> Req {
        Req { max: Some(self.mon), ..Req::open(p) }
    }
    fn cur_req(&self) -> Option<Req> {
        let i = self.item()?;
        Some(Req { page: self.page, develop: self.develop, layer: self.layer, ..self.req(&i.path) })
    }
    fn ask(&mut self, rq: Req, prio: i32) {
        let e = self.cache.get(&CKey::of(&rq));
        let have = e.is_some_and(|e| e.err.is_some() || if rq.max.is_some() { e.prev.is_some() || e.full.is_some() } else { rq.svg_px == 0 && e.full.is_some() });
        if have || self.pending.contains(&rq) {
            return;
        }
        self.pending.insert(rq.clone());
        let (tx, tag) = (self.tx.clone(), hash(&rq));
        self.pool.push(prio, tag, move || {
            let r = load(&rq);
            tx.send(Msg::Image(rq, r));
        });
    }
    /// İlk dosya pencere açılmadan çözülmeye başlar; aynı iş ikinci kez istenmesin.
    pub fn adopt(&mut self, rq: Req) {
        self.pending.insert(rq);
    }
    fn preload(&mut self) {
        let mut n = self.items.len() as i32;
        let mut v = vec![];
        // Çok sayfalı belgede komşu dosyalar yerine komşu sayfalar hazırlanır.
        let pages = if self.doc() { self.pages() as i32 } else { 0 };
        if let (true, Some(rq)) = (pages > 1, self.cur_req()) {
            for (k, off) in [0, self.dir, -self.dir, self.dir * 2].into_iter().enumerate() {
                let j = self.page as i32 + off;
                if j >= 0 && j < pages {
                    v.push((Req { page: j as u32, ..rq.clone() }, 100 - 10 * k as i32));
                }
            }
            n = 0;
        }
        for (k, off) in [0, self.dir, -self.dir, self.dir * 2, self.dir * 3].into_iter().enumerate() {
            let j = self.idx as i32 + off;
            if j >= 0 && j < n && (k == 0 || self.items[j as usize].kind.is_image()) {
                let p = self.items[j as usize].path.clone();
                v.push((self.req(&p), 100 - 10 * k as i32));
            }
        }
        let keep: HashSet<u64> = v.iter().map(|(r, _)| hash(r)).collect();
        self.pool.retain(|t| keep.contains(&t));
        self.pending.retain(|r| keep.contains(&hash(r)));
        for (r, p) in v {
            self.ask(r, p);
        }
        self.evict();
    }
    fn evict(&mut self) {
        self.tick += 1;
        let near: HashSet<PathBuf> = (-2..=3).filter_map(|o| self.items.get((self.idx as i64 + o * self.dir as i64) as usize)).map(|i| i.path.clone()).collect();
        let t = self.tick;
        // Açık belgenin yalnızca yakın sayfaları korunur; uzun belgeler belleği doldurmaz.
        let (here, page) = (if self.doc() { self.item().map(|i| i.path.clone()) } else { None }, self.page);
        let is_near = |k: &CKey| near.contains(&k.path) && (here.as_ref() != Some(&k.path) || k.page.abs_diff(page) <= 2);
        for (k, e) in self.cache.iter_mut() {
            if is_near(k) {
                e.used = t;
            }
        }
        let cur = self.item().map(|i| i.path.clone());
        // Geçilen görüntülerin tam çözünürlüğü hemen bırakılır, ön izlemesi tutulur.
        for (k, e) in self.cache.iter_mut() {
            if (Some(&k.path) != cur.as_ref() || here.is_some() && k.page != page) && e.prev.is_some() {
                e.full = None;
            }
        }
        let mut total: usize = self.cache.values().map(|e| e.bytes()).sum();
        while total > BUDGET {
            let Some(k) = self.cache.iter().filter(|(k, _)| !is_near(k)).min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone()) else { break };
            total -= self.cache.remove(&k).map_or(0, |e| e.bytes());
        }
    }
    /// Görüntü hazır olduğunda: animasyonu başlat, üst veriyi iste.
    fn after_image(&mut self) {
        if self.cur().is_some_and(|c| c.info.animated) && self.anim.is_none() {
            let (gen, path, tx) = (self.gen, self.items[self.idx].path.clone(), self.tx.clone());
            self.anim = Some(Anim { gen, frames: vec![], done: false, cur: 0, img: None, on: true, speed: 100, next: Instant::now(), shrunk: false, bytes: 0 });
            let alive = self.anim_gen();
            alive.store(gen, std::sync::atomic::Ordering::SeqCst);
            std::thread::spawn(move || {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    crate::decode::frames(&path, |p, ms| {
                        tx.send(Msg::Frame(gen, p, ms));
                        alive.load(std::sync::atomic::Ordering::SeqCst) == gen
                    })
                }));
                tx.send(Msg::FramesDone(gen, matches!(r, Ok(Ok(())))));
            });
        }
    }
    fn anim_gen(&self) -> Arc<std::sync::atomic::AtomicU64> {
        static G: std::sync::OnceLock<Arc<std::sync::atomic::AtomicU64>> = std::sync::OnceLock::new();
        G.get_or_init(Default::default).clone()
    }
    pub fn ask_meta(&mut self) {
        let Some(i) = self.item() else { return };
        if i.url || !i.kind.is_image() || self.meta_req.as_ref() == Some(&i.path) {
            return;
        }
        let p = i.path.clone();
        self.meta_req = Some(p.clone());
        let tx = self.tx.clone();
        self.bg.push(1000, 0, move || {
            let (v, g) = crate::meta::read(&p);
            tx.send(Msg::Exif(p, v, g));
        });
    }

    // ---------------------------------------------------------------- arka plandan gelenler
    pub fn drain(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.on_msg(m);
        }
    }
    fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Image(rq, res) => {
                self.pending.remove(&rq);
                let k = CKey::of(&rq);
                let cur = self.ckey().as_ref() == Some(&k);
                self.tick += 1;
                let used = self.tick;
                match res {
                    Ok(l) => {
                        let Some(img) = self.g.img(&l.tex) else { return self.oops("Görüntü ekran kartına aktarılamadı") };
                        let e = self.cache.entry(k).or_default();
                        e.used = used;
                        e.err = None;
                        let rd = Ready { img, pix: l.pix, hdr: l.hdr, info: l.info, hist: l.hist, ms: l.ms };
                        if rq.max.is_some() { e.prev = Some(rd) } else { e.full = Some(rd) }
                        if cur {
                            self.ev_tex = None;
                            self.after_image();
                            if self.doc() && rq.max.is_some() {
                                self.preload(); // sayfa sayısı artık belli
                            }
                        }
                    }
                    Err(x) => {
                        let e = self.cache.entry(k).or_default();
                        if e.prev.is_none() {
                            e.err = Some(x);
                        }
                        // RAW işlenemiyorsa gömülü önizlemeye geri dönülür.
                        if cur && rq.develop {
                            self.set_variant(self.page, false, None);
                            self.oops("Bu RAW verisi işlenemedi, önizleme gösteriliyor");
                        }
                    }
                }
            }
            Msg::Variants(k, v) => {
                if self.video && self.p.key == k {
                    self.p.variants = v;
                }
            }
            Msg::Thumb(k, r) => {
                let t = match r.ok().and_then(|t| self.g.img(&t)) {
                    Some(i) => Thumb::Ok(i, self.tick),
                    None => Thumb::Fail,
                };
                self.thumbs.insert(k, t);
                if self.thumbs.len() > 900 {
                    let keep = self.last_want.clone();
                    let mut v: Vec<(u64, String)> = self.thumbs.iter().filter(|(k, _)| !keep.contains(*k)).map(|(k, t)| (if let Thumb::Ok(_, u) = t { *u } else { 0 }, k.clone())).collect();
                    v.sort();
                    for (_, k) in v.into_iter().take(300) {
                        self.thumbs.remove(&k);
                    }
                }
            }
            Msg::Exif(p, v, g) => {
                if self.item().is_some_and(|i| i.path == p) {
                    self.meta = Some((p, v, g));
                }
            }
            Msg::Frame(g, p, ms) => {
                if let Some(a) = self.anim.as_mut().filter(|a| a.gen == g) {
                    // Çok uzun animasyonlarda belleği korumak için kareler yarı boyuta indirilir.
                    let half = |p: &Pix| crate::decode::shrink(p, (p.w / 2).max(1), (p.h / 2).max(1));
                    let base = a.frames.first().map_or(p.w, |f| f.0.w);
                    let mut p = p;
                    while p.w > base {
                        let w = p.w;
                        p = half(&p);
                        if p.w == w {
                            break;
                        }
                    }
                    a.bytes += p.data.len();
                    a.frames.push((p, ms));
                    if a.bytes > 900 << 20 {
                        a.frames.iter_mut().for_each(|f| f.0 = half(&f.0));
                        a.bytes /= 4;
                        a.shrunk = true;
                    }
                }
            }
            Msg::FramesDone(g, ok) => {
                if let Some(a) = self.anim.as_mut().filter(|a| a.gen == g) {
                    a.done = true;
                    if !ok && a.frames.len() < 2 {
                        self.anim = None;
                    }
                }
            }
            Msg::Folder(d, v) => {
                if self.source == Source::Folder(d) {
                    self.replace_items(v);
                }
            }
            Msg::FolderChanged => {
                if let Source::Folder(d) = self.source.clone() {
                    self.relist(d);
                }
            }
            Msg::Library(l) => {
                self.home.scanning = false;
                self.home.scanned = true;
                self.home.lib = l;
                self.build_rows();
                if self.home.again {
                    self.scan_library();
                }
            }
            Msg::Playlist(src, r) => match r {
                Ok(p) => {
                    let one = p.items.len() == 1;
                    self.toast = None;
                    self.store.add_list(&p.name, &src);
                    if one {
                        self.play_items(p.items, 0, p.name);
                    } else {
                        self.leave_media();
                        self.set_items(p.items, 0, Source::List(p.name));
                        self.browse();
                    }
                }
                Err(e) => self.oops(e),
            },
            Msg::Player(r) => match r {
                Ok(m) => {
                    self.p.ready(m);
                    let px = self.g.px;
                    self.p.resize(px.0, px.1);
                }
                Err(e) => self.oops(e),
            },
            Msg::Progress(id, p) => {
                if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                    j.p = p;
                }
            }
            Msg::Done(id, r) => {
                self.jobs.retain(|j| j.id != id);
                match r {
                    Ok((t, f)) => self.toast = Some(Toast { text: t, until: Instant::now() + Duration::from_secs(5), bad: false, file: f }),
                    Err(e) => self.oops(e),
                }
            }
            Msg::Hdr(rq, ev, p) => {
                self.ev_busy = false;
                let k = CKey::of(&rq);
                if self.ckey().as_ref() == Some(&k) {
                    if let Some(i) = upload(&p).ok().and_then(|t| self.g.img(&t)) {
                        self.ev_tex = Some((k, ev, i));
                    }
                }
            }
        }
    }
    fn replace_items(&mut self, v: Vec<Item>) {
        let old: HashMap<PathBuf, (u64, std::time::SystemTime)> = self.items.iter().map(|i| (i.path.clone(), (i.size, i.time))).collect();
        let cur = self.item().map(|i| i.path.clone());
        // Başka programda değiştirilen dosyalar yeniden okunur.
        let changed: HashSet<PathBuf> = v.iter().filter(|i| old.get(&i.path).is_some_and(|o| *o != (i.size, i.time))).map(|i| i.path.clone()).collect();
        if !changed.is_empty() {
            self.cache.retain(|k, _| !changed.contains(&k.path));
            self.thumbs.retain(|k, _| !changed.contains(Path::new(k)));
            self.pending.retain(|r| !changed.contains(&r.path));
            self.meta_req = None;
        }
        let at = cur.as_ref().and_then(|c| v.iter().position(|i| &i.path == c));
        match at {
            Some(i) => {
                self.items = v;
                self.idx = i;
                self.home.dirty = true;
                if self.screen == Screen::View && self.kind().is_image() {
                    self.preload();
                    if cur.is_some_and(|c| changed.contains(&c)) {
                        self.anim = None;
                    }
                }
            }
            None if v.is_empty() => {
                // Listelenmeyen türde tek dosya açıkken klasör boş görünebilir.
                if cur.as_ref().is_none_or(|c| !c.exists()) {
                    self.items = v;
                    self.go_home();
                }
            }
            None => {
                let exists = cur.as_ref().is_some_and(|c| c.exists());
                if exists {
                    return; // gizli ya da bilinmeyen türde dosya: tek başına göstermeye devam et
                }
                self.items = v;
                self.home.dirty = true;
                if self.screen == Screen::View {
                    let i = self.idx;
                    self.show(i);
                }
            }
        }
    }
    /// Ekranı hemen yenilemeyi gerektiren bir olay olduysa true döner.
    /// mpv yalnızca oynattığı kaliteyi bildirir; seçeneklerin tümü yayının ana listesinden okunur.
    fn ask_variants(&mut self) {
        if !self.p.variants.is_empty() || !self.p.is_hls() {
            return;
        }
        let Some(it) = self.item() else { return };
        let o = |k: &str| it.opts.iter().find(|o| o.0 == k).map(|o| o.1.clone()).unwrap_or_default();
        let (key, ua, rf, tx) = (it.key(), o("user-agent"), o("referrer"), self.tx.clone());
        std::thread::spawn(move || {
            let b = if crate::items::is_url(&key) { crate::net::get_as(&key, 1 << 20, &ua, &rf) } else { crate::decode::read_file(std::path::Path::new(&key)) };
            if let Ok(b) = b {
                tx.send(Msg::Variants(key, crate::playlist::variants(&String::from_utf8_lossy(&b))));
            }
        });
    }
    pub fn on_player(&mut self) -> bool {
        let evs = self.p.pump();
        let any = !evs.is_empty();
        for e in evs {
            match e {
                Ev::Swap(p) => self.g.set_video(p),
                Ev::Loaded => {
                    if !self.video {
                        self.p.stop();
                        continue;
                    }
                    self.mark();
                    self.ask_variants();
                }
                Ev::Shown => {
                    self.shown = true;
                }
                Ev::Ended => {
                    self.mark();
                    let next_media = self.items.get(self.idx + 1).is_some_and(|i| i.kind.is_media());
                    if self.video && next_media && self.st.num("siradaki", 1.0) > 0.0 && self.p.str("loop-file") != "inf" {
                        let i = self.idx + 1;
                        self.show(i);
                    }
                }
                Ev::Failed(e) => {
                    if self.video {
                        let u = self.item().is_some_and(|i| i.url);
                        self.shown = false;
                        self.oops(if u { "Yayına ulaşılamadı. Adres kapalı ya da geçici olarak erişilemiyor olabilir.".into() } else { format!("Dosya oynatılamadı: {e}") });
                    }
                }
            }
        }
        if self.video && self.last_mark.elapsed().as_secs() >= 10 && !self.p.flag("pause") {
            self.mark();
        }
        any
    }

    // ---------------------------------------------------------------- zaman ilerletme
    /// Durağan değilse true döner (yeni kare gerekir).
    pub fn advance(&mut self) -> bool {
        let now = Instant::now();
        let mut more = false;
        // Animasyon kareleri
        if let Some(a) = self.anim.as_mut() {
            let first = a.img.is_none();
            if !a.frames.is_empty() && (first || a.on && now >= a.next) {
                let n = if first { 0 } else { a.cur + 1 };
                let n = if n >= a.frames.len() { if a.done { 0 } else { a.cur } } else { n };
                if n != a.cur || first {
                    a.cur = n;
                    a.next = now + Duration::from_millis(a.frames[n].1 as u64 * 100 / a.speed.max(10) as u64);
                    self.anim_show();
                }
            }
        }
        if let Some(t) = self.slideshow {
            if now >= t && !self.video {
                if self.doc() {
                    self.slideshow = Some(now + Duration::from_secs_f64(self.st.num("slayt", 4.0)));
                }
                self.turn(1);
            }
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.until) {
            self.toast = None;
            more = true;
        }
        // Yakınlaştırma
        if !self.video && self.screen == Screen::View {
            if let Some((w, h)) = self.dims() {
                let target = if self.v.fit { self.fit_z() } else { self.v.tz };
                let k = 1.0 - (-self.dt * 20.0).exp();
                let v = &mut self.v;
                if v.snap || (target / v.z - 1.0).abs() < 0.0015 {
                    v.z = target;
                } else {
                    v.z = (v.z.ln() + (target.ln() - v.z.ln()) * k).exp();
                    more = true;
                }
                if v.fit {
                    let c = (w / 2.0, h / 2.0);
                    let d = ((v.c.0 - c.0).abs() + (v.c.1 - c.1).abs()) * v.z;
                    if v.snap || d < 0.5 {
                        v.c = c;
                    } else {
                        v.c = (v.c.0 + (c.0 - v.c.0) * k, v.c.1 + (c.1 - v.c.1) * k);
                        more = true;
                    }
                } else if let Some((sx, sy, ix, iy)) = v.anchor {
                    let (z, sc) = (v.z, self.g.scale);
                    let a = self.area();
                    self.v.c = (ix - (sx - a.cx()) * sc / z, iy - (sy - a.cy()) * sc / z);
                }
                // Belgede tekerlek ve ok tuşları yumuşakça kaydırır.
                if self.glide != 0.0 {
                    let s = if self.glide.abs() * self.v.z < 0.5 { self.glide } else { self.glide * k };
                    self.v.c.1 += s;
                    self.glide -= s;
                    more |= self.glide != 0.0;
                }
                self.v.snap = false;
                self.clamp_c();
                // Ön izleme yetersiz kalınca tam çözünürlük (ya da daha büyük SVG) istenir.
                let need = self.cur().map(|c| (c.info.nat, c.img.w, c.info.full, target * c.info.nat.0 as f32));
                if let Some((nat, tw, full, shown)) = need {
                    let svg = self.kind().vector();
                    if !full && shown > tw as f32 * 1.04 && (svg || tw < nat.0) {
                        if let Some(mut rq) = self.cur_req() {
                            rq.max = None;
                            if svg {
                                let long = shown * nat.0.max(nat.1) as f32 / nat.0 as f32;
                                rq.svg_px = ((long * 1.25 / 256.0).ceil() as u32 * 256).min(8192);
                                if self.cur().is_some_and(|c| c.img.w.max(c.img.h) >= 8190) {
                                    rq.svg_px = 0;
                                }
                            }
                            if !svg || rq.svg_px > 0 {
                                self.ask(rq, 200);
                            }
                        }
                    }
                }
            }
            self.hdr_update();
        }
        more
    }
    fn hdr_update(&mut self) {
        if self.ev_busy || self.ev == 0.0 || self.ev_tex.as_ref().is_some_and(|t| t.1 == self.ev) {
            return;
        }
        let (Some(h), Some(rq)) = (self.cur().and_then(|c| c.hdr.clone()), self.cur_req()) else { return };
        self.ev_busy = true;
        let (tx, ev) = (self.tx.clone(), self.ev);
        self.pool.push(300, 0, move || {
            let p = crate::decode::tonemap(&h, ev);
            tx.send(Msg::Hdr(rq, ev, p));
        });
    }
    /// Çizilecek doku: animasyon karesi, HDR pozlaması ya da en iyi çözünürlük.
    pub fn shown_img(&self) -> Option<&Img> {
        if let Some(i) = self.anim.as_ref().and_then(|a| a.img.as_ref()) {
            return Some(i);
        }
        if self.ev != 0.0 {
            if let Some((_, _, i)) = &self.ev_tex {
                return Some(i);
            }
        }
        self.cur().map(|c| &c.img)
    }
    fn anim_show(&mut self) {
        if let Some(a) = self.anim.as_mut() {
            if let Some(f) = a.frames.get(a.cur) {
                a.img = upload(&f.0).ok().and_then(|t| self.g.img(&t));
            }
        }
    }
    fn clamp_c(&mut self) {
        let Some((w, h)) = self.dims() else { return };
        let (a, k) = (self.area(), self.v.z / self.g.scale);
        let f = |c: f32, d: f32, vis: f32| {
            let half = vis / 2.0 / k;
            if d <= half * 2.0 { d / 2.0 } else { c.clamp(half - 40.0 / k, d - half + 40.0 / k) }
        };
        if self.crop.is_none() {
            self.v.c = (f(self.v.c.0, w, a.w), f(self.v.c.1, h, a.h));
        }
    }
    /// Bir sonraki zamanlı olaya kadar beklenebilecek süre.
    pub fn next_wake(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut t: Vec<Instant> = vec![];
        if let Some(a) = &self.anim {
            if a.on && a.frames.len() > 1 {
                t.push(a.next);
            }
        }
        t.extend(self.slideshow);
        t.extend(self.toast.iter().flat_map(|t| [t.until, t.until - Duration::from_millis(200)]));
        if self.chrome > 0.0 && (self.full || self.video) {
            t.push(self.moved + Duration::from_millis(2300));
        }
        if self.hover.is_some() {
            t.push(self.hover_at + Duration::from_millis(560));
        }
        if self.video && self.panel == Some(Tab::Info) || !self.jobs.is_empty() || self.url.is_some() || self.home.search_on {
            t.push(now + Duration::from_millis(500));
        }
        if self.screen == Screen::Home {
            t.push(now + Duration::from_secs(20));
        }
        t.into_iter().filter(|x| *x > now).min().map(|x| x - now + Duration::from_millis(1))
    }

    // ---------------------------------------------------------------- yakınlaştırma
    pub fn zoom_at(&mut self, f: f32, at: (f32, f32)) {
        if self.cur().is_none() || self.video {
            return;
        }
        let cur = if self.v.fit { self.fit_z() } else { self.v.tz };
        let fit = self.fit_z();
        let mut z = (cur * f).clamp((fit * 0.5).min(0.05), 64.0);
        // %100'den ve sığdırmadan geçerken orada dur.
        self.glide = 0.0;
        for s in [self.one(), fit] {
            if (cur < s * 0.999 && z > s) || (cur > s * 1.001 && z < s) {
                z = s;
            }
        }
        let (ix, iy) = self.to_image(at.0, at.1);
        self.v.fit = (z - fit).abs() < fit * 0.002;
        self.v.tz = z;
        self.v.anchor = Some((at.0, at.1, ix, iy));
    }
    pub fn center(&self) -> (f32, f32) {
        let a = self.area();
        (a.cx(), a.cy())
    }
    /// Açık öğe sayfalı bir belge mi?
    pub fn doc(&self) -> bool {
        self.kind() == Kind::Pdf && !self.video
    }
    /// Belgenin sayfa sayısı; ilk sayfa çizilene kadar 0.
    pub fn pages(&self) -> u32 {
        let Some(i) = self.item() else { return 0 };
        self.cache.iter().filter(|(k, _)| k.path == i.path).filter_map(|(_, e)| e.best()).map(|r| r.info.pages).max().unwrap_or(0)
    }
    /// Film şeridindeki öğe sayısı ve seçili olanı: belgede sayfalar, diğerlerinde dosyalar.
    pub fn strip_n(&self) -> (usize, usize) {
        if self.doc() { (self.pages() as usize, self.page as usize) } else { (self.items.len(), self.idx) }
    }
    /// %100'ün karşılığı: belgede gerçek kâğıt boyu, görüntüde piksel piksel.
    pub fn one(&self) -> f32 {
        if self.doc() { self.g.scale } else { 1.0 }
    }
    /// Sayfaya gider; `end` ise sayfanın altından, değilse üstünden başlar.
    pub fn go_page(&mut self, n: u32, end: bool) {
        let n = n.min(self.pages().max(1) - 1);
        self.dir = if n >= self.page { 1 } else { -1 };
        self.page = n;
        self.ev_tex = None;
        self.crop = None;
        (self.glide, self.acc) = (0.0, 0.0);
        self.turned = Instant::now();
        self.v.anchor = None;
        if self.v.fit {
            self.v.snap = true;
        } else {
            self.v.c.1 = if end { 1e7 } else { -1e7 }; // sayfa ölçüsü belli olunca kenara oturur
        }
        self.preload();
    }
    /// Önceki/sonraki: belgede sayfa, belgenin ucunda ve diğer türlerde dosya.
    fn turn(&mut self, d: i32) {
        if self.doc() {
            let p = self.page as i32 + d;
            if p >= 0 && p < self.pages() as i32 {
                return self.go_page(p as u32, false);
            }
            if self.items.len() < 2 {
                return self.say(if d > 0 { "Son sayfadasınız" } else { "İlk sayfadasınız" });
            }
        }
        self.step(d);
    }
    /// Belgeyi dikey kaydırır (DIP, aşağı artı); sayfanın sonunda sıradaki sayfaya geçer.
    pub fn scroll(&mut self, dy: f32, notch: f32) {
        let Some((_, h)) = self.dims() else { return };
        let (a, k) = (self.area(), self.v.tz / self.g.scale);
        let half = a.h / 2.0 / k;
        if !self.v.fit && h > half * 2.0 {
            let (lo, hi) = (half - 40.0 / k, h - half + 40.0 / k);
            let at = (self.v.c.1 + self.glide).clamp(lo, hi);
            let to = (at + dy / k).clamp(lo, hi);
            if (to - at).abs() * k > 1.0 {
                self.v.anchor = None;
                self.v.c.1 = self.v.c.1.clamp(lo, hi);
                self.glide = to - self.v.c.1;
                self.acc = 0.0;
                return;
            }
        }
        // Dokunmatik yüzeyin süzülmesi sayfaları art arda çevirmesin.
        if self.turned.elapsed() < Duration::from_millis(if notch.abs() >= 1.0 { 60 } else { 260 }) {
            return;
        }
        self.acc += notch;
        if self.acc.abs() < 0.99 {
            return;
        }
        let d = self.acc.signum() as i32;
        self.acc = 0.0;
        let p = self.page as i32 + d;
        if p >= 0 && p < self.pages() as i32 {
            self.go_page(p as u32, d < 0);
        } else {
            self.say(if d > 0 { "Son sayfadasınız" } else { "İlk sayfadasınız" });
        }
    }
    fn fit_width(&mut self) {
        let Some((w, _)) = self.dims() else { return };
        self.v.tz = self.area().w * self.g.scale / w;
        self.v.anchor = None;
        self.v.c = (w / 2.0, if self.v.fit { -1e7 } else { self.v.c.1 });
        self.v.fit = false;
    }
    fn toggle_actual(&mut self, at: (f32, f32)) {
        if self.doc() && self.v.fit {
            return self.fit_width();
        }
        if !self.v.fit {
            self.v.fit = true;
        } else {
            let f = self.fit_z();
            let (ix, iy) = self.to_image(at.0, at.1);
            self.v.tz = if f < 0.98 { 1.0 } else { 2.0 * f.max(1.0) };
            self.v.fit = false;
            self.v.anchor = Some((at.0, at.1, ix, iy));
        }
    }

    // ---------------------------------------------------------------- arka plan işleri
    fn job(&mut self, title: &str, f: impl FnOnce(&Tx, u64) -> Result<(String, Option<PathBuf>), String> + Send + 'static) {
        self.gen += 1;
        let id = self.gen + (1 << 40);
        self.jobs.push(JobUi { id, title: title.into(), p: -1.0 });
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&tx, id)));
            tx.send(Msg::Done(id, r.unwrap_or_else(|_| Err("İşlem beklenmedik biçimde durdu".into()))));
        });
    }
    /// Düzenlemeler uygulanmış tam çözünürlüklü görüntüyü üretir (arka planda çağrılır).
    fn recipe(&self) -> Option<impl Fn() -> Result<Pix, String> + Send + 'static> {
        let mut rq = self.cur_req()?;
        rq.max = None;
        let nat = self.cur()?.info.nat;
        if rq.svg_px == 0 && self.kind() == Kind::Svg {
            rq.svg_px = nat.0.max(nat.1).max(2048);
        }
        let (adj, ev, v) = (self.adj, self.ev, self.v);
        let frame = self.anim.as_ref().and_then(|a| a.frames.get(a.cur)).map(|f| Pix { w: f.0.w, h: f.0.h, data: f.0.data.clone(), opaque: f.0.opaque });
        let frame = std::sync::Mutex::new(frame);
        let crop = self.crop.as_ref().map(|c| c.r);
        let dims = self.dims()?;
        Some(move || {
            let taken = frame.lock().unwrap().take();
            let mut p = match taken {
                Some(p) => p,
                None => {
                    let o = crate::decode::decode(&rq)?;
                    match (&o.hdr, ev != 0.0) {
                        (Some(h), true) => crate::decode::tonemap(h, ev),
                        _ => Arc::try_unwrap(o.pix).unwrap_or_else(|a| Pix { w: a.w, h: a.h, data: a.data.clone(), opaque: a.opaque }),
                    }
                }
            };
            if !adj.is_zero() {
                export::apply(&mut p, &adj.matrix());
            }
            p = export::transform(p, v.rot, v.fh, v.fv);
            if let Some(c) = crop {
                let k = p.w as f32 / dims.0;
                p = export::crop(&p, (c.x * k).round() as u32, (c.y * k).round() as u32, (c.w * k).round() as u32, (c.h * k).round() as u32);
            }
            Ok(p)
        })
    }
    fn save_as(&mut self, suffix: &str, f: Fmt, q: f32, scale: u32) {
        let (Some(i), Some(rec)) = (self.item().cloned(), self.recipe()) else { return self.oops("Görüntü henüz hazır değil") };
        let Some(dst) = shell::save_dialog(self.hwnd, &sibling(&i.path, suffix, f.ext()), f.label(), f.ext()) else { return };
        self.job("Dışa aktarılıyor", move |_, _| {
            let mut p = rec()?;
            if scale < 100 {
                p = crate::decode::shrink(&p, (p.w * scale / 100).max(1), (p.h * scale / 100).max(1));
            }
            export::save(&p, &dst, f, q)?;
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((format!("Kaydedildi: {}, {}×{}, {}", file_name(&dst), p.w, p.h, fmt_size(n)), Some(dst)))
        });
    }
    /// Özgün dosyanın yanına kopya yazar; hiçbir dosyanın üzerine yazmaz.
    fn beside(&mut self, title: &str, suffix: &str, ext: &str, f: impl FnOnce(&Path) -> Result<(Vec<u8>, String), String> + Send + 'static) {
        let Some(i) = self.item().cloned() else { return };
        let dst = sibling(&i.path, suffix, ext);
        self.job(title, move |_, _| {
            let (d, note) = f(&i.path)?;
            write_atomic(&dst, &d).map_err(|e| format!("Kaydedilemedi: {e}"))?;
            Ok((format!("{} oluşturuldu{note}", file_name(&dst)), Some(dst)))
        });
    }
    fn tool(&mut self, t: Tool) {
        let Some(it) = self.item().cloned() else { return };
        let p = it.path.clone();
        match t {
            Tool::Strip => self.beside("Bilgiler temizleniyor", "-temiz", &ext_of(&p), |p| {
                let b = crate::decode::read_file(p)?;
                let o = export::strip_metadata(&b)?;
                let n = b.len() - o.len().min(b.len());
                Ok((o, format!(", {} kişisel bilgi silindi", fmt_size(n as u64))))
            }),
            Tool::Under(kb) => {
                let Some(rec) = self.recipe() else { return };
                self.beside("Küçültülüyor", &format!("-{}", if kb >= 1000 { format!("{}MB", kb / 1000) } else { format!("{kb}KB") }), "jpg", move |_| {
                    let (d, q, s) = export::jpeg_under(&rec()?, kb as usize * 1000)?;
                    let n = d.len() as u64;
                    Ok((d, format!(", {}, {}×{}, kalite %{:.0}", fmt_size(n), s.0, s.1, q * 100.0)))
                })
            }
            Tool::Trim => {
                let Some(rec) = self.recipe() else { return };
                self.beside("Kenarlar kırpılıyor", "-kırpılmış", "png", move |_| {
                    let p = rec()?;
                    let (x, y, w, h) = export::trim_box(&p).ok_or("Görüntü tümüyle saydam")?;
                    if (w, h) == (p.w, p.h) {
                        return Err("Kırpılacak saydam kenar yok".into());
                    }
                    Ok((export::encode(&export::crop(&p, x, y, w, h), Fmt::Png, 1.0)?, format!(", {w}×{h}")))
                })
            }
            Tool::Ico => {
                let Some(rec) = self.recipe() else { return };
                self.beside("Simge hazırlanıyor", "", "ico", move |_| Ok((export::ico(&rec()?)?, String::new())))
            }
            Tool::SvgPng(px) => self.beside("PNG hazırlanıyor", &format!("-{px}px"), "png", move |p| {
                let o = crate::decode::decode(&Req { svg_px: px, ..Req::full(p) })?;
                Ok((export::encode(&o.pix, Fmt::Png, 1.0)?, format!(", {}×{}", o.pix.w, o.pix.h)))
            }),
            Tool::FitWidth => self.fit_width(),
            Tool::GoTo => {
                self.ask_for = Ask::Page;
                self.url = Some(Field::default());
            }
            Tool::Unlock => {
                self.ask_for = Ask::Password;
                self.url = Some(Field::default());
            }
            Tool::SvgCopy => match std::fs::read_to_string(&p) {
                Ok(s) if shell::copy_text(self.hwnd, &s) => self.say("SVG kodu kopyalandı"),
                _ => self.oops("SVG kodu okunamadı (sıkıştırılmış olabilir)"),
            },
            Tool::Page(d) if self.doc() => self.go_page((self.page as i32 + d).max(0) as u32, false),
            Tool::PageSet(n) if self.doc() => self.go_page(n, false),
            Tool::Page(d) => {
                let Some(c) = self.cur() else { return };
                let (cur, n) = (c.info.page as i32, c.info.pages as i32);
                self.set_variant((cur + d).clamp(0, n - 1) as u32, self.develop, self.layer);
            }
            Tool::PageSet(n) => self.set_variant(n, self.develop, self.layer),
            Tool::Develop(on) => {
                self.set_variant(self.page, on, None);
                if on {
                    self.say("RAW verisi işleniyor…");
                }
            }
            Tool::Layer(l) => self.set_variant(self.page, self.develop, l),
            Tool::LayerSave => self.beside("Katman kaydediliyor", &format!("-katman{}", self.layer.map_or(0, |l| l + 1)), "png", {
                let l = self.layer;
                move |p| {
                    let o = crate::decode::decode(&Req { layer: l, ..Req::full(p) })?;
                    Ok((export::encode(&o.pix, Fmt::Png, 1.0)?, String::new()))
                }
            }),
            Tool::PagesAll => {
                let n = self.cur().map_or(1, |c| c.info.pages);
                self.job("Sayfalar kaydediliyor", move |tx, id| {
                    let dir = sibling_dir(&p, "-sayfalar")?;
                    for i in 0..n {
                        let o = crate::decode::decode(&Req { page: i, ..Req::full(&p) })?;
                        export::save(&o.pix, &dir.join(format!("sayfa-{:03}.png", i + 1)), Fmt::Png, 1.0)?;
                        tx.send(Msg::Progress(id, (i + 1) as f32 / n as f32));
                    }
                    Ok((format!("{n} sayfa kaydedildi"), Some(dir)))
                });
            }
            Tool::FramesAll => self.job("Kareler kaydediliyor", move |_, _| {
                let dir = sibling_dir(&p, "-kareler")?;
                let mut n = 0;
                let mut bad = None;
                crate::decode::frames(&p, |f, _| {
                    n += 1;
                    bad = export::save(&f, &dir.join(format!("kare-{n:04}.png")), Fmt::Png, 1.0).err();
                    bad.is_none()
                })?;
                bad.map_or(Ok((format!("{n} kare kaydedildi"), Some(dir))), Err)
            }),
            Tool::FrameSave => {
                let n = self.anim.as_ref().map_or(0, |a| a.cur) + 1;
                self.save_as(&format!("-kare{n}"), Fmt::Png, 1.0, 100)
            }
            Tool::AnimPlay => {
                if let Some(a) = self.anim.as_mut() {
                    a.on = !a.on;
                    a.next = Instant::now();
                }
            }
            Tool::AnimStep(d) => {
                if let Some(a) = self.anim.as_mut().filter(|a| !a.frames.is_empty()) {
                    a.on = false;
                    a.cur = (a.cur as i32 + d).rem_euclid(a.frames.len() as i32) as usize;
                }
                self.anim_show();
            }
            Tool::AnimSpeed(s) => {
                if let Some(a) = self.anim.as_mut() {
                    a.speed = s;
                    a.on = true;
                }
            }
            Tool::AnimMp4 => self.convert(Conv::Mp4, 0, 8000),
            Tool::RawJpeg => self.beside("Önizleme çıkarılıyor", "-önizleme", "jpg", |p| {
                let b = crate::decode::read_file(p)?;
                let (j, w, h) = crate::decode::embedded_jpeg(&b).ok_or("Bu dosyada gömülü önizleme yok")?;
                let end = j.windows(2).enumerate().skip(4).filter(|(_, w)| *w == [0xFF, 0xD9]).map(|(i, _)| i + 2).next_back().unwrap_or(j.len());
                Ok((j[..end].to_vec(), format!(", {w}×{h}")))
            }),
            Tool::Bg(b) => self.st.set("zemin", b),
            Tool::Quick(f) => {
                let Some(rec) = self.recipe() else { return };
                let q = self.ex_q;
                let page = if self.doc() { format!("-sayfa-{}", self.page + 1) } else { String::new() };
                self.beside("Dönüştürülüyor", &page, f.ext(), move |_| {
                    let d = export::encode(&rec()?, f, q)?;
                    let n = d.len() as u64;
                    Ok((d, format!(", {}", fmt_size(n))))
                })
            }
            Tool::Pick => self.picking = !self.picking,
            Tool::Wallpaper => {
                let native = matches!(it.kind, Kind::Jpeg | Kind::Png) && self.v.rot == 0 && self.adj.is_zero();
                if native {
                    if shell::wallpaper(&p) { self.say("Duvar kâğıdı değiştirildi") } else { self.oops("Duvar kâğıdı değiştirilemedi") }
                } else if let Some(rec) = self.recipe() {
                    let dst = self.st.path.with_file_name("duvar-kagidi.png");
                    self.job("Duvar kâğıdı hazırlanıyor", move |_, _| {
                        export::save(&rec()?, &dst, Fmt::Png, 1.0)?;
                        if shell::wallpaper(&dst) { Ok(("Duvar kâğıdı değiştirildi".into(), None)) } else { Err("Duvar kâğıdı değiştirilemedi".into()) }
                    });
                }
            }
            Tool::Print => {
                if !shell::exec(self.hwnd, "print", &it.key()) {
                    self.oops("Bu tür için yazdırma uygulaması bulunamadı. JPEG olarak dışa aktarıp yazdırabilirsiniz.");
                }
            }
            Tool::OpenWith => shell::open_with(self.hwnd, &p),
            Tool::Reveal => shell::reveal(&p),
            Tool::CopyPath => {
                if shell::copy_text(self.hwnd, &it.key()) {
                    self.say(if it.url { "Adres kopyalandı" } else { "Dosya yolu kopyalandı" });
                }
            }
            Tool::Map => {
                if let Some((_, _, Some((a, b)))) = &self.meta {
                    let u = format!("https://www.openstreetmap.org/?mlat={a:.6}&mlon={b:.6}#map=15/{a:.6}/{b:.6}");
                    shell::exec(self.hwnd, "open", &u);
                }
            }
        }
    }
    fn set_variant(&mut self, page: u32, develop: bool, layer: Option<usize>) {
        (self.page, self.develop, self.layer) = (page, develop, layer);
        self.ev_tex = None;
        self.v.fit = true;
        self.v.snap = true;
        if let Some(rq) = self.cur_req() {
            self.ask(rq, 150);
        }
    }
    fn convert(&mut self, k: Conv, h: i32, kbps: i32) {
        let Some(it) = self.item().cloned() else { return };
        if it.url && k != Conv::Mp3 && self.p.ab.0.is_none() {
            return self.oops("Canlı yayın dönüştürülemez. Kayıtlı bir videoda deneyin.");
        }
        let range = match self.p.ab {
            (Some(a), Some(b)) if b > a + 0.05 => Some((a, b)),
            _ => None,
        };
        if range.is_none() && matches!(k, Conv::Lossless) {
            return self.oops("Önce A ve B noktalarını işaretleyin");
        }
        if k == Conv::Gif && range.map_or(self.p.num("duration"), |r| r.1 - r.0) > 60.0 {
            return self.oops("GIF için en fazla 60 saniyelik bir aralık seçin (A ve B noktaları)");
        }
        let (suf, ext) = match k {
            Conv::Mp4 => (if h > 0 { format!("-{h}p") } else { "-dönüştürülmüş".into() }, "mp4".to_string()),
            Conv::Gif => ("".into(), "gif".into()),
            Conv::Mp3 => ("".into(), "mp3".into()),
            Conv::Lossless => ("-kesit".into(), "mkv".into()),
        };
        let base = if it.url { shell::save_dir().join(format!("{}.x", safe_name(&it.title))) } else { it.path.clone() };
        let Some(dst) = shell::save_dialog(self.hwnd, &sibling(&base, &suf, &ext), &ext.to_uppercase(), &ext) else { return };
        if dst == it.path {
            return self.oops("Özgün dosyanın üzerine yazılamaz; başka bir ad seçin");
        }
        self.job(["MP4 hazırlanıyor", "GIF hazırlanıyor", "Ses ayrılıyor", "Kesiliyor"][k as usize], move |tx, id| {
            crate::mpv::convert(&it.path, &dst, k, range, h as u32, kbps.max(500) as u32, |p| tx.send(Msg::Progress(id, p)))?;
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((format!("Kaydedildi: {}, {}", file_name(&dst), fmt_size(n)), Some(dst)))
        });
    }

    // ---------------------------------------------------------------- komutlar
    pub fn act(&mut self, a: Act) {
        let keep_menu = matches!(a, Act::Menu(_) | Act::Slide(_));
        let had = self.menu.map(|m| m.0);
        if !keep_menu {
            self.menu = None;
        }
        match a {
            Act::Block | Act::Canvas | Act::Caption | Act::CloseMenu | Act::Slide(_) => {}
            Act::Min => self.want_min = true,
            Act::Max => self.want_max = true,
            Act::Close => self.quit = true,
            Act::Open => {
                if let Some(p) = shell::open_dialog(self.hwnd, shell::Pick::Media) {
                    self.open_path(&p);
                }
            }
            Act::OpenUrl => {
                let clip = shell::paste_text(self.hwnd).map(|s| s.trim().to_string()).filter(|s| is_url(s) && !s.contains('\n')).unwrap_or_default();
                let n = clip.chars().count();
                self.ask_for = Ask::Url;
                self.url = Some(Field { text: clip, caret: n, all: n > 0 });
            }
            Act::UrlGo => {
                if self.ask_for != Ask::Url {
                    let Some(f) = self.url.take() else { return };
                    if self.ask_for == Ask::Page {
                        match f.text.trim().parse::<u32>() {
                            Ok(n) if n >= 1 && n <= self.pages() => self.go_page(n - 1, false),
                            _ => {
                                self.oops(format!("1 ile {} arasında bir sayfa yazın", self.pages()));
                                self.url = Some(f);
                            }
                        }
                    } else if let Some(p) = self.item().map(|i| i.path.clone()) {
                        crate::pdf::set_password(&p, &f.text);
                        self.cache.retain(|k, _| k.path != p);
                        let s = p.to_string_lossy().into_owned();
                        self.thumbs.retain(|k, _| !k.ends_with(&s));
                        self.last_want.clear();
                        self.preload();
                    }
                    return;
                }
                if let Some(f) = self.url.take() {
                    let t = f.text.trim().trim_matches('"').to_string();
                    if is_url(&t) {
                        self.open_url(&t);
                    } else if !t.is_empty() && Path::new(&t).exists() {
                        self.open_path(Path::new(&t));
                    } else {
                        self.oops("Geçerli bir adres girin (https://, rtsp://, udp://…)");
                        self.url = Some(f);
                    }
                }
            }
            Act::UrlCancel => self.url = None,
            Act::AddFolder => {
                if let Some(d) = shell::open_dialog(self.hwnd, shell::Pick::Folder) {
                    self.store.add_dir(&d);
                    self.scan_library();
                    self.home.again = true;
                    self.say("Klasör kitaplığa eklendi, taranıyor…");
                }
            }
            Act::DropDir(i) => {
                if i < self.store.dirs.len() {
                    let d = self.store.dirs.remove(i);
                    self.store.save_dirs();
                    self.scan_library();
                    self.home.again = true;
                    self.say(format!("{} kitaplıktan çıkarıldı, dosyalar yerinde duruyor", file_name(&d)));
                }
            }
            Act::Rescan => {
                self.scan_library();
                self.say("Klasörler taranıyor…");
            }
            Act::ClearSeen => {
                // İlk basış sorar, ikincisi siler.
                if !std::mem::replace(&mut self.home.sure, true) {
                    return;
                }
                self.home.sure = false;
                self.store.seen.clear();
                self.store.save_seen();
                self.build_rows();
                self.say("İzleme geçmişi temizlendi");
            }
            Act::Settings => {
                self.go_home();
                self.act(Act::HomeTab(crate::ayar::TAB));
            }
            Act::Paste => {
                if let Some(t) = shell::paste_text(self.hwnd) {
                    let t = t.trim().trim_matches('"').to_string();
                    if is_url(&t) {
                        self.open_url(&t);
                    } else if Path::new(&t).exists() {
                        self.open_path(Path::new(&t));
                    }
                }
            }
            Act::Copy => self.copy(),
            Act::Next => self.turn(1),
            Act::Prev => self.turn(-1),
            Act::Goto(i) => self.show(i),
            Act::Home => self.go_home(),
            Act::Browse => {
                if self.screen == Screen::Browse { self.show(self.home.sel) } else { self.browse() }
            }
            Act::Back => self.back(),
            Act::Zoom(d) => {
                let c = self.center();
                self.zoom_at(if d > 0 { 1.5 } else { 1.0 / 1.5 }, c)
            }
            Act::Fit => self.v.fit = true,
            Act::Actual => {
                let c = self.center();
                let (ix, iy) = self.to_image(c.0, c.1);
                self.v.anchor = Some((c.0, c.1, ix, iy));
                self.v.tz = self.one();
                self.v.fit = false;
            }
            Act::Rot(d) => {
                // Ayna açıkken de ekranda beklenen yöne dönsün.
                let d = if self.v.fh != self.v.fv { -d } else { d };
                self.v.rot = (self.v.rot as i32 + d).rem_euclid(4) as u8;
                self.v.fit = true;
                self.v.snap = true;
                self.crop = None;
            }
            Act::Flip(h) => {
                if h { self.v.fh = !self.v.fh } else { self.v.fv = !self.v.fv }
            }
            Act::ResetEdit => {
                self.adj = Adjust::default();
                self.ev = 0.0;
                (self.v.rot, self.v.fh, self.v.fv) = (0, false, false);
                self.v.fit = true;
                self.v.snap = true;
            }
            Act::SaveRot => {
                let Some(p) = self.item().map(|i| i.path.clone()) else { return };
                let r = crate::decode::read_file(&p).and_then(|b| {
                    let cur = crate::decode::read_exif(&b).map(|e| crate::decode::exif_orient(&e)).unwrap_or(1);
                    export::jpeg_set_orientation(&b, export::compose_orientation(cur, self.v.rot, self.v.fh, self.v.fv))
                });
                match r.and_then(|b| write_atomic(&p, &b).map_err(|e| format!("Kaydedilemedi: {e}"))) {
                    Ok(()) => {
                        self.cache.retain(|k, _| k.path != p);
                        self.thumbs.remove(&*p.to_string_lossy());
                        self.meta_req = None;
                        let i = self.idx;
                        self.show(i);
                        self.say("Yön kaydedildi, kalite kaybı yok");
                    }
                    Err(e) => self.oops(e),
                }
            }
            Act::Panel(t) => {
                if self.panel == Some(t) {
                    self.panel = None;
                } else {
                    self.panel = Some(t);
                    self.last_tab = t;
                    self.panel_y = 0.0;
                }
            }
            Act::ClosePanel => self.panel = None,
            Act::StripBar => {
                self.strip = !self.strip;
                self.st.set("serit", self.strip as u8);
            }
            Act::Full => self.want_full = true,
            Act::Slideshow => {
                if self.slideshow.take().is_none() {
                    self.slideshow = Some(Instant::now() + Duration::from_secs_f64(self.st.num("slayt", 4.0)));
                    if !self.full {
                        self.want_full = true;
                    }
                }
            }
            Act::Delete => self.delete(),
            Act::Crop => self.toggle_crop(),
            Act::CropRatio(n) => {
                if let Some(c) = self.crop.as_mut() {
                    c.ratio = n;
                }
                self.crop_fit_ratio();
            }
            Act::CropSave => {
                let f = if matches!(self.kind(), Kind::Png | Kind::Svg | Kind::Webp | Kind::Gif) { Fmt::Png } else { Fmt::Jpeg };
                self.save_as("-kırpılmış", f, 0.95, 100);
                self.crop = None;
                self.v.fit = true;
            }
            Act::SlReset(s) => {
                let t = self.sl_default(s);
                self.slide(s, t, true);
            }
            Act::ExFmt(f) => self.ex_fmt = f,
            Act::ExScale(s) => self.ex_scale = s,
            Act::Export => self.save_as("-kopya", self.ex_fmt, self.ex_q, self.ex_scale),
            Act::Tool(t) => self.tool(t),
            Act::Menu(m) => {
                self.menu = if had == Some(m) { None } else { Some((m, self.mouse.0, self.mouse.1)) };
                self.menu_sel = -1;
            }
            Act::SortBy(s) => {
                self.sort = s;
                self.st.set("siralama", s as u8);
                let cur = self.item().map(|i| i.path.clone());
                if matches!(self.source, Source::Folder(_)) {
                    sort(&mut self.items, s);
                    self.idx = cur.and_then(|c| self.items.iter().position(|i| i.path == c)).unwrap_or(0);
                    self.home.dirty = true;
                }
            }
            Act::Theme(t) => {
                self.st.set("tema", t);
                self.apply_theme();
            }
            Act::Register => match std::env::current_exe().map_err(|e| e.to_string()).and_then(|e| shell::register("Software", &e)) {
                Ok(()) => {
                    shell::exec(self.hwnd, "open", "ms-settings:defaultapps?registeredAppUser=Better");
                    self.say("Açılan Windows ayarlarından Better'ı seçin");
                }
                Err(e) => self.oops(format!("Kayıt yapılamadı: {e}")),
            },
            Act::Help => self.help = !self.help,
            Act::Play => self.p.toggle(),
            Act::Skip(s) => self.p.seek_rel(s as f64),
            Act::Mute => self.p.cmd(&["cycle", "mute"]),
            Act::Track(k, id) => {
                self.p.set(k, &if id <= 0 { "no".to_string() } else { id.to_string() });
                if k == "sid" && id > 0 {
                    self.p.set("sub-visibility", "yes");
                }
            }
            Act::SubLoad => {
                if let Some(f) = shell::open_dialog(self.hwnd, shell::Pick::Subs) {
                    self.p.cmd(&["sub-add", &f.to_string_lossy(), "select"]);
                    self.say(format!("Altyazı eklendi: {}", file_name(&f)));
                }
            }
            Act::Set(k, v) => {
                self.st.set(k, v);
                self.live_opts();
            }
            Act::Speed(s) => {
                self.p.set("speed", &format!("{:.2}", s as f64 / 100.0));
                self.say(format!("Hız: {}×", fmt_num(s as f64 / 100.0, 2)));
            }
            Act::Loop => {
                let on = self.p.str("loop-file") == "inf";
                self.p.set("loop-file", if on { "no" } else { "inf" });
                self.say(if on { "Tekrar kapalı" } else { "Bu dosya tekrarlanacak" });
            }
            Act::AbSet(n) => {
                let t = self.p.num("time-pos");
                match n {
                    0 => self.p.ab.0 = Some(t),
                    1 => self.p.ab.1 = Some(t),
                    _ => self.p.ab = (None, None),
                }
                if let (Some(a), Some(b)) = self.p.ab {
                    if b <= a {
                        self.p.ab = if n == 0 { (Some(t), None) } else { (None, Some(t)) };
                    }
                }
                let s = |v: Option<f64>| v.map_or("no".to_string(), |v| format!("{v:.3}"));
                self.p.set("ab-loop-a", &s(self.p.ab.0));
                self.p.set("ab-loop-b", &s(self.p.ab.1));
            }
            Act::Step(d) => self.p.cmd(&[if d > 0 { "frame-step" } else { "frame-back-step" }]),
            Act::Shot => {
                let Some(it) = self.item().cloned() else { return };
                let base = if it.url { shell::save_dir().join(format!("{}.x", safe_name(&it.title))) } else { it.path.clone() };
                let dst = sibling(&base, &format!("-{}", fmt_time(self.p.num("time-pos")).replace(':', ".")), "png");
                self.p.cmd(&["screenshot-to-file", &dst.to_string_lossy(), "video"]);
                self.toast = Some(Toast { text: format!("Kare kaydedildi: {}", file_name(&dst)), until: Instant::now() + Duration::from_secs(4), bad: false, file: Some(dst) });
            }
            Act::Conv(k, h, b) => self.convert(k, h, b),
            Act::VRot => {
                let n = (self.p.int("video-rotate") + 90) % 360;
                self.p.set("video-rotate", &n.to_string());
            }
            Act::Chapter(i) => self.p.set("chapter", &i.to_string()),
            Act::SaveList => {
                let base = match &self.source {
                    Source::Folder(d) => d.join(format!("{}.x", file_name(d))),
                    Source::List(n) => shell::save_dir().join(format!("{}.x", safe_name(n))),
                    Source::None => return,
                };
                if let Some(d) = shell::save_dialog(self.hwnd, &sibling(&base, "", "m3u8"), "M3U8", "m3u8") {
                    let v: Vec<Item> = self.items.iter().filter(|i| i.kind.is_media()).cloned().collect();
                    if v.is_empty() {
                        return self.oops("Listeye eklenecek video ya da müzik yok");
                    }
                    match crate::playlist::write(&d, &v) {
                        Ok(()) => {
                            self.store.add_list(&d.file_stem().unwrap_or_default().to_string_lossy(), &d.to_string_lossy());
                            self.say(format!("{} öğelik liste kaydedildi", v.len()))
                        }
                        Err(e) => self.oops(format!("Liste kaydedilemedi: {e}")),
                    }
                }
            }
            Act::HomeTab(t) => {
                self.home.tab = t;
                self.home.sure = false;
                self.home.focus = (0, 0);
                self.home.sy = 0.0;
                self.home.tby = 0.0;
                self.home.on_tabs = false;
                self.build_rows();
            }
            Act::Card(r, c) => self.open_card(r, c),
            Act::Search => {
                self.home.search_on = true;
                self.home.query.all = !self.home.query.text.is_empty();
            }
            Act::Group(g) => {
                self.home.group = g;
                self.home.dirty = true;
                self.home.by = 0.0;
                self.home.tby = 0.0;
            }
            Act::Pick(i) => {
                self.from = Screen::Browse;
                self.show(i)
            }
            Act::ShowFile => {
                if let Some(f) = self.toast.take().and_then(|t| t.file) {
                    shell::reveal(&f);
                }
            }
            Act::CardOpen => {
                let (r, c) = self.home.focus;
                self.open_card(r, c)
            }
            Act::Rate(n) => {
                self.p.set_rate(n);
                self.say(if n > 0 { format!("Yayın kalitesi: {}", crate::player::fmt_rate(n)) } else { "Yayın kalitesi: otomatik".into() });
            }
            Act::Feature(i) => {
                self.home.focus = (0, i);
                self.home.on_tabs = false;
            }
            Act::Forget => self.forget(),
        }
    }
    pub fn apply_theme(&mut self) {
        self.sys_dark = shell::system_dark();
        let d = self.dark();
        self.g.set_dark(d);
        crate::dark_frame(self.hwnd, d);
    }
    /// Seçilen tema: 0 sistem, 1 açık, 2 koyu.
    pub fn dark(&self) -> bool {
        match self.st.num("tema", 0.0) as u8 {
            1 => false,
            2 => true,
            _ => self.sys_dark,
        }
    }
    pub fn closing(&mut self) {
        if self.video {
            self.mark();
        }
        self.st.save();
    }
    pub fn context(&mut self) {
        if self.crop.is_some() || self.url.is_some() || self.help || self.menu.take().is_some() {
            return;
        }
        let over = self.hit(self.mouse).map(|h| h.act.clone());
        let ok = match self.screen {
            Screen::View => over == Some(Act::Canvas) && self.item().is_some(),
            Screen::Home => {
                if let Some(Act::Card(r, c)) = over {
                    self.home.focus = (r, c);
                    true
                } else {
                    false
                }
            }
            Screen::Browse => false,
        };
        if ok {
            self.menu = Some((Menu::Context, self.mouse.0, self.mouse.1));
            self.menu_sel = -1;
        }
    }
    /// Sürüklenen ya da komut satırından verilen dosyalar.
    pub fn dropped(&mut self, v: Vec<PathBuf>) {
        if v.len() == 1 {
            return self.open_path(&v[0]);
        }
        let mut items: Vec<Item> = v.iter().flat_map(|p| if p.is_dir() { list_dir(p, self.sort) } else { vec![Item::file(&std::path::absolute(p).unwrap_or(p.clone()))] }).filter(|i| !matches!(i.kind, Kind::Unknown | Kind::Playlist)).collect();
        if items.is_empty() {
            return self.oops("Bırakılan dosyalarda gösterilebilecek bir şey yok");
        }
        sort(&mut items, Sort::Name);
        self.from = Screen::View;
        self.set_items(items, 0, Source::List("Seçilen dosyalar".into()));
        self.show(0);
    }
    /// Klavye kullanımı tam ekranda denetimleri göstermez; odak halkasını öne alır.
    pub fn moved_by_key(&mut self) {
        self.hover = None;
        self.hover_at = Instant::now();
    }
    pub fn live_opts(&mut self) {
        self.p.sub_pos = -1;
        for (k, v) in crate::player::sub_opts(&self.st).into_iter().chain(crate::player::render_opts(&self.st)) {
            self.p.set(&k, &v);
        }
    }
    pub fn back(&mut self) {
        if self.help {
            self.help = false;
        } else if self.url.is_some() {
            self.url = None;
        } else if self.home.search_on {
            self.home.search_on = false;
            self.home.query = Field::default();
            self.home.dirty = true;
        } else if self.picking {
            self.picking = false;
        } else if self.crop.is_some() {
            self.crop = None;
            self.v.fit = true;
        } else if self.slideshow.is_some() {
            self.slideshow = None;
        } else if self.screen == Screen::View && self.from != Screen::View {
            self.leave_media();
            self.screen = self.from;
            self.home.sel = self.idx;
            self.home.reveal = true;
            if self.from == Screen::Home {
                self.build_rows();
            }
        } else if self.full {
            self.want_full = true;
        } else if self.screen == Screen::Browse {
            self.go_home();
        } else if self.panel.is_some() {
            self.panel = None;
        }
    }
    fn copy(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        if it.url {
            return self.tool(Tool::CopyPath);
        }
        if it.kind.is_image() {
            let edited = !self.adj.is_zero() || self.v.rot != 0 || self.v.fh || self.v.fv || self.ev != 0.0;
            let Some(rec) = self.recipe() else { return };
            let h = self.hwnd.0 as isize;
            self.job("Kopyalanıyor", move |_, _| {
                let p = rec()?;
                if shell::copy_media(HWND(h as *mut _), if edited { None } else { Some(&it.path) }, Some(&p)) {
                    Ok(("Kopyalandı".into(), None))
                } else {
                    Err("Pano meşgul, yeniden deneyin".into())
                }
            });
        } else if shell::copy_media(self.hwnd, Some(&it.path), None) {
            self.say("Dosya kopyalandı");
        }
    }
    fn delete(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        if it.url || self.screen != Screen::View {
            return;
        }
        if self.video {
            self.p.stop(); // dosya kilidi bırakılsın
            std::thread::sleep(Duration::from_millis(120));
        }
        if shell::recycle(self.hwnd, &it.path) {
            self.items.remove(self.idx);
            self.home.dirty = true;
            if self.items.is_empty() {
                self.go_home();
            } else {
                let i = self.idx.min(self.items.len() - 1);
                self.show(i);
            }
            self.say(format!("{} çöp kutusuna taşındı", it.title));
        } else {
            if self.video {
                let i = self.idx;
                self.show(i);
            }
            self.oops("Dosya silinemedi; başka bir program kullanıyor olabilir");
        }
    }

    // ---------------------------------------------------------------- kırpma
    fn toggle_crop(&mut self) {
        if self.video || self.cur().is_none() {
            return;
        }
        if self.crop.take().is_none() {
            let (w, h) = self.dims().unwrap();
            self.crop = Some(Crop { r: r(w * 0.08, h * 0.08, w * 0.84, h * 0.84), ratio: 0 });
        }
        self.v.fit = true;
        self.panel = None;
    }
    fn crop_ratio(&self) -> Option<f32> {
        let (w, h) = self.dims()?;
        match self.crop.as_ref()?.ratio {
            1 => Some(w / h),
            2 => Some(1.0),
            3 => Some(4.0 / 3.0),
            4 => Some(16.0 / 9.0),
            5 => Some(4.0 / 5.0),
            6 => Some(9.0 / 16.0),
            _ => None,
        }
    }
    fn crop_fit_ratio(&mut self) {
        let (Some(k), Some((w, h))) = (self.crop_ratio(), self.dims()) else { return };
        let cw = (w * 0.9).min(h * 0.9 * k);
        let ch = cw / k;
        if let Some(c) = self.crop.as_mut() {
            c.r = r((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        }
    }
    /// Kenar bitleri: 1 sol, 2 üst, 4 sağ, 8 alt; 16 taşıma.
    pub fn crop_hit(&self, m: (f32, f32)) -> u8 {
        let Some(c) = &self.crop else { return 0 };
        let (x0, y0) = self.to_screen(c.r.x, c.r.y);
        let (x1, y1) = self.to_screen(c.r.right(), c.r.bottom());
        let d = 12.0;
        if m.0 < x0 - d || m.0 > x1 + d || m.1 < y0 - d || m.1 > y1 + d {
            return 0;
        }
        let e = ((m.0 - x0).abs() < d) as u8 | (((m.1 - y0).abs() < d) as u8) << 1 | (((m.0 - x1).abs() < d) as u8) << 2 | (((m.1 - y1).abs() < d) as u8) << 3;
        if e == 0 { 16 } else { e }
    }
    fn crop_drag(&mut self, edge: u8, at: (f32, f32), o: (f32, f32, f32, f32)) {
        let k = self.v.z / self.g.scale;
        let (dx, dy) = ((self.mouse.0 - at.0) / k, (self.mouse.1 - at.1) / k);
        let Some((w, h)) = self.dims() else { return };
        let ratio = self.crop_ratio();
        let (mut x0, mut y0, mut x1, mut y1) = (o.0, o.1, o.0 + o.2, o.1 + o.3);
        let min = 16f32.min(w).min(h);
        if edge == 16 {
            let (nx, ny) = ((o.0 + dx).clamp(0.0, w - o.2), (o.1 + dy).clamp(0.0, h - o.3));
            (x0, y0, x1, y1) = (nx, ny, nx + o.2, ny + o.3);
        } else {
            if edge & 1 != 0 { x0 = (x0 + dx).clamp(0.0, x1 - min) }
            if edge & 4 != 0 { x1 = (x1 + dx).clamp(x0 + min, w) }
            if edge & 2 != 0 { y0 = (y0 + dy).clamp(0.0, y1 - min) }
            if edge & 8 != 0 { y1 = (y1 + dy).clamp(y0 + min, h) }
            if let Some(q) = ratio {
                // Sürüklenmeyen köşe sabit kalır, sonuç görüntünün içinde tutulur.
                let (mut nw, mut nh) = (x1 - x0, y1 - y0);
                if edge & 5 == 0 { nw = nh * q } else { nh = nw / q }
                let (ax, ay) = (if edge & 1 != 0 { x1 } else { x0 }, if edge & 2 != 0 { y1 } else { y0 });
                let mw = if edge & 1 != 0 { ax } else { w - ax };
                let mh = if edge & 2 != 0 { ay } else { h - ay };
                let s = (mw / nw).min(mh / nh).min(1.0);
                nw *= s;
                nh *= s;
                x0 = if edge & 1 != 0 { ax - nw } else { ax };
                y0 = if edge & 2 != 0 { ay - nh } else { ay };
                (x1, y1) = (x0 + nw, y0 + nh);
            }
        }
        if let Some(c) = self.crop.as_mut() {
            c.r = r(x0, y0, x1 - x0, y1 - y0);
        }
    }

    // ---------------------------------------------------------------- kaydırıcılar
    /// (değer 0-1, görünen metin)
    pub fn sl_get(&self, s: Sl) -> (f32, String) {
        let pct = |v: f32| format!("{:+.0}", v * 100.0);
        let n = |k: &str, d: f64| self.st.num(k, d) as f32;
        match s {
            Sl::Exposure => ((self.adj.exposure + 2.0) / 4.0, fmt_num(self.adj.exposure as f64, 2)),
            Sl::Contrast => ((self.adj.contrast + 1.0) / 2.0, pct(self.adj.contrast)),
            Sl::Saturation => ((self.adj.saturation + 1.0) / 2.0, pct(self.adj.saturation)),
            Sl::Temp => ((self.adj.temp + 1.0) / 2.0, pct(self.adj.temp)),
            Sl::Quality => ((self.ex_q - 0.3) / 0.7, format!("%{:.0}", self.ex_q * 100.0)),
            Sl::HdrEv => ((self.ev + 6.0) / 12.0, format!("{} EV", fmt_num(self.ev as f64, 1))),
            Sl::Seek => {
                let d = self.p.num("duration");
                (if d > 0.0 { (self.p.num("time-pos") / d) as f32 } else { 0.0 }, String::new())
            }
            Sl::Page => (self.page as f32 / (self.pages().max(2) - 1) as f32, format!("{} / {}", self.page + 1, self.pages())),
            Sl::Volume => (self.vol / 130.0, format!("%{:.0}", self.vol)),
            Sl::SubSize => ((n("altyazi_boyut", 1.0) - 0.4) / 2.1, format!("%{:.0}", n("altyazi_boyut", 1.0) * 100.0)),
            Sl::SubPos => (n("altyazi_konum", 95.0) / 100.0, format!("%{:.0}", n("altyazi_konum", 95.0))),
            Sl::SubOutline => (n("altyazi_kontur", 2.2) / 6.0, fmt_num(self.st.num("altyazi_kontur", 2.2), 1)),
            Sl::SubDelay => ((self.p.num("sub-delay") as f32 + 10.0) / 20.0, format!("{} sn", fmt_num(self.p.num("sub-delay"), 1))),
            Sl::AudioDelay => ((self.p.num("audio-delay") as f32 + 2.0) / 4.0, format!("{} sn", fmt_num(self.p.num("audio-delay"), 2))),
            Sl::VBright | Sl::VContrast | Sl::VSat | Sl::VGamma => {
                let v = n(vkey(s).0, 0.0);
                ((v + 100.0) / 200.0, format!("{v:+.0}"))
            }
        }
    }
    fn sl_default(&self, s: Sl) -> f32 {
        match s {
            Sl::Quality => (0.92 - 0.3) / 0.7,
            Sl::Volume => 100.0 / 130.0,
            Sl::SubSize => 0.6 / 2.1,
            Sl::SubPos => 0.95,
            Sl::SubOutline => 2.2 / 6.0,
            Sl::Seek => 0.0,
            _ => 0.5,
        }
    }
    pub fn slide(&mut self, s: Sl, t: f32, last: bool) {
        let t = t.clamp(0.0, 1.0);
        // Ortadaki sıfıra yapışma
        let mid = |t: f32| if (t - 0.5).abs() < 0.018 { 0.0 } else { t * 2.0 - 1.0 };
        match s {
            Sl::Exposure => self.adj.exposure = mid(t) * 2.0,
            Sl::Contrast => self.adj.contrast = mid(t),
            Sl::Saturation => self.adj.saturation = mid(t),
            Sl::Temp => self.adj.temp = mid(t),
            Sl::Quality => self.ex_q = 0.3 + 0.7 * t,
            Sl::HdrEv => self.ev = (mid(t) * 60.0).round() / 10.0,
            Sl::Seek => {
                let d = self.p.num("duration");
                if d > 0.0 {
                    // Sürüklerken anahtar karelere, bırakınca tam yere gider: 4K'da bile akıcı.
                    self.p.cmd(&["seek", &format!("{:.3}", d * t as f64), if last { "absolute+exact" } else { "absolute+keyframes" }]);
                }
            }
            Sl::Page => {
                let n = (t * (self.pages().max(1) - 1) as f32).round() as u32;
                if n != self.page {
                    self.go_page(n, false);
                }
            }
            Sl::Volume => {
                self.vol = (t * 130.0).round();
                if (self.vol - 100.0).abs() < 3.0 {
                    self.vol = 100.0;
                }
                self.p.set("volume", &format!("{:.0}", self.vol));
                self.p.set("mute", "no");
                self.st.set("ses", self.vol);
            }
            Sl::SubSize => self.st.set("altyazi_boyut", format!("{:.2}", 0.4 + 2.1 * t)),
            Sl::SubPos => self.st.set("altyazi_konum", format!("{:.0}", t * 100.0)),
            Sl::SubOutline => self.st.set("altyazi_kontur", format!("{:.1}", t * 6.0)),
            Sl::SubDelay => self.p.set("sub-delay", &format!("{:.1}", mid(t) * 10.0)),
            Sl::AudioDelay => self.p.set("audio-delay", &format!("{:.2}", mid(t) * 2.0)),
            Sl::VBright | Sl::VContrast | Sl::VSat | Sl::VGamma => {
                let v = format!("{:.0}", mid(t) * 100.0);
                let (k, m) = vkey(s);
                self.st.set(k, &v);
                self.p.set(m, &v);
            }
        }
        if matches!(s, Sl::SubSize | Sl::SubPos | Sl::SubOutline) {
            self.live_opts();
        }
    }
    pub fn volume(&mut self, d: f32) {
        let v = (self.vol + d).clamp(0.0, 130.0);
        self.slide(Sl::Volume, v / 130.0, true);
        self.say(format!("Ses %{:.0}", self.vol));
    }

    // ---------------------------------------------------------------- fare
    pub fn hit(&self, p: (f32, f32)) -> Option<&Hot> {
        self.hot.iter().rev().find(|h| h.r.has(p))
    }
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        if (x, y) != self.mouse {
            self.moved = Instant::now();
        }
        self.mouse = (x, y);
        self.inside = true;
        let h = self.hit((x, y)).map(|h| h.act.clone()).filter(|a| !matches!(a, Act::Block | Act::Canvas | Act::Caption));
        if h != self.hover {
            self.hover = h;
            self.hover_at = Instant::now();
        }
        match self.drag {
            Drag::Pan { at, c, .. } => {
                let (dx, dy) = (x - at.0, y - at.1);
                if dx.abs() + dy.abs() > 3.0 {
                    let k = self.v.z / self.g.scale;
                    if !self.v.fit {
                        self.v.anchor = None;
                        self.v.c = (c.0 - dx / k, c.1 - dy / k);
                    }
                    self.drag = Drag::Pan { at, c, moved: true };
                }
            }
            Drag::Slide(s, a) => self.slide(s, (x - a.x) / a.w, false),
            Drag::Crop { edge, at, r0 } => self.crop_drag(edge, at, r0),
            Drag::None => {}
        }
    }
    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.mouse_move(x, y);
        let Some((act, a)) = self.hit((x, y)).map(|h| (h.act.clone(), h.r)) else { return };
        if self.menu.is_some() && matches!(act, Act::Canvas | Act::Caption) {
            self.menu = None;
            self.press = None;
            return;
        }
        if self.home.search_on && !matches!(act, Act::Search) && self.home.query.text.is_empty() {
            self.home.search_on = false;
        }
        match &act {
            Act::Slide(s) => {
                let track = a.inset(0.0);
                self.drag = Drag::Slide(*s, track);
                self.slide(*s, (x - track.x) / track.w, false);
            }
            Act::Canvas => {
                let e = self.crop_hit((x, y));
                self.drag = if let (Some(c), true) = (&self.crop, e > 0) {
                    Drag::Crop { edge: e, at: (x, y), r0: (c.r.x, c.r.y, c.r.w, c.r.h) }
                } else {
                    self.glide = 0.0;
                    Drag::Pan { at: (x, y), c: self.v.c, moved: false }
                };
            }
            _ => {}
        }
        self.press = Some(act);
    }
    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.mouse_move(x, y);
        let d = std::mem::replace(&mut self.drag, Drag::None);
        let Some(p) = self.press.take() else { return };
        if let Drag::Slide(s, a) = d {
            return self.slide(s, (x - a.x) / a.w, true);
        }
        if p == Act::Canvas {
            if let Drag::Pan { moved: false, .. } = d {
                if self.picking {
                    if let Some((_, c)) = self.pixel() {
                        let hex = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
                        if shell::copy_text(self.hwnd, &hex) {
                            self.say(format!("{hex} kopyalandı"));
                        }
                    }
                }
            }
            return;
        }
        if self.hit((x, y)).is_some_and(|h| h.act == p) {
            self.act(p);
        }
    }
    pub fn double(&mut self, x: f32, y: f32) {
        if self.hit((x, y)).is_some_and(|h| h.act == Act::Canvas) && !self.picking && self.crop.is_none() && self.screen == Screen::View {
            if self.video { self.want_full = true } else { self.toggle_actual((x, y)) }
        } else {
            self.mouse_down(x, y);
        }
    }
    pub fn wheel(&mut self, d: f32, ctrl: bool, horiz: bool) {
        self.moved = Instant::now();
        let m = self.mouse;
        if self.panel.is_some() && self.panel_rect().has(m) && self.screen == Screen::View {
            self.panel_y = (self.panel_y - d * 70.0).clamp(0.0, (self.panel_h - self.panel_rect().h + 60.0).max(0.0));
            return;
        }
        if self.screen != Screen::View {
            return self.home_wheel(d, horiz);
        }
        if self.menu.is_some() {
            return;
        }
        if horiz {
            if d.abs() >= 0.9 {
                self.turn(if d > 0.0 { 1 } else { -1 });
            }
        } else if self.video {
            self.volume(d.signum() * 5.0);
        } else if self.strip_on() && self.chrome > 0.5 && m.1 > self.g.size().1 - STRIP - 16.0 {
            self.turn(if d > 0.0 { -1 } else { 1 });
        } else if self.doc() && !ctrl {
            self.scroll(-d * 120.0, -d);
        } else {
            // Dokunmatik yüzey sıkıştırması Ctrl ile gelir ve ince adımlıdır.
            self.zoom_at((d * if ctrl { 0.35 } else { 0.22 }).exp(), m);
        }
    }
    /// İmlecin altındaki piksel: konum ve RGBA.
    pub fn pixel(&self) -> Option<((i32, i32), [u8; 4])> {
        let c = self.cur()?;
        let (dw, dh) = self.dims()?;
        let (x, y) = self.to_image(self.mouse.0, self.mouse.1);
        if x < 0.0 || y < 0.0 || x >= dw || y >= dh {
            return None;
        }
        // Görünümden kaynağa: önce ayna, sonra ters döndürme.
        let (mut u, mut v) = (x / dw, y / dh);
        if self.v.fh {
            u = 1.0 - u;
        }
        if self.v.fv {
            v = 1.0 - v;
        }
        let (u, v) = match self.v.rot {
            1 => (v, 1.0 - u),
            2 => (1.0 - u, 1.0 - v),
            3 => (1.0 - v, u),
            _ => (u, v),
        };
        let p = self.anim.as_ref().and_then(|a| a.frames.get(a.cur)).map(|f| &f.0).unwrap_or(&c.pix);
        let (px, py) = (((u * p.w as f32) as u32).min(p.w - 1), ((v * p.h as f32) as u32).min(p.h - 1));
        let i = (py as usize * p.w as usize + px as usize) * 4;
        let q = &p.data[i..i + 4];
        let a = q[3].max(1) as u32;
        let un = |c: u8| (c as u32 * 255 / a).min(255) as u8;
        Some(((x as i32, y as i32), [un(q[2]), un(q[1]), un(q[0]), q[3]]))
    }

    // ---------------------------------------------------------------- klavye
    pub fn char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        if let Some(f) = self.url.as_mut() {
            f.insert(&c.to_string());
        } else if self.screen == Screen::Browse {
            if !self.home.search_on {
                if c == ' ' {
                    return;
                }
                self.home.search_on = true;
            }
            self.home.query.insert(&c.to_string());
            self.home.dirty = true;
        }
    }
    pub fn key(&mut self, vk: u16, ctrl: bool, shift: bool) {
        let paste = ctrl && vk == b'V' as u16;
        // Metin alanı açıksa önce o alır.
        let hwnd = self.hwnd;
        if self.url.is_some() || self.home.search_on && self.screen == Screen::Browse {
            let url = self.url.is_some();
            let f = if let Some(f) = self.url.as_mut() { f } else { &mut self.home.query };
            if paste {
                if let Some(t) = shell::paste_text(hwnd) {
                    f.insert(t.trim());
                }
                self.home.dirty = true;
                return;
            }
            if ctrl && vk == b'A' as u16 {
                f.all = true;
                return;
            }
            if vk == 0x0D && url {
                return self.act(Act::UrlGo);
            }
            let nav = !url && matches!(vk, 0x25..=0x28);
            if !nav && f.key(vk) {
                self.home.dirty = true;
                return;
            }
            if vk != 0x1B && (url || !nav && vk != 0x0D) {
                return;
            }
        }
        if vk == 0x1B {
            if self.menu.take().is_some() {
                return;
            }
            return self.back();
        }
        if self.menu.is_some() && matches!(vk, 0x26 | 0x28 | 0x0D) {
            return self.menu_key(vk);
        }
        if self.help {
            self.help = false;
            return;
        }
        let img = !self.video;
        if ctrl {
            let a = match vk as u8 {
                b'O' => Act::Open,
                b'U' => Act::OpenUrl,
                b'C' if shift => Act::Tool(Tool::CopyPath),
                b'C' => Act::Copy,
                b'V' => Act::Paste,
                b'S' if self.screen == Screen::View && img => Act::Export,
                b'S' => Act::SaveList,
                b'H' => Act::Home,
                b'P' if img => Act::Tool(Tool::Print),
                b'G' if self.screen == Screen::View && self.doc() => Act::Tool(Tool::GoTo),
                b'W' | b'Q' => Act::Close,
                0xBC => Act::Settings,
                b'F' => {
                    if self.screen == Screen::View {
                        self.browse();
                    }
                    Act::Search
                }
                // Belge açıkken de dosyalar arasında geçer.
                0x25 if self.screen == Screen::View => return self.step(-1),
                0x27 if self.screen == Screen::View => return self.step(1),
                _ => return,
            };
            return self.act(a);
        }
        if vk == 0x7A {
            return self.act(Act::Full);
        }
        if vk == 0x70 {
            return self.act(Act::Help);
        }
        if self.screen != Screen::View {
            return self.home_key(vk);
        }
        if self.crop.is_some() {
            if vk == 0x0D {
                self.act(Act::CropSave);
            } else if vk == b'C' as u16 {
                self.act(Act::Crop);
            }
            return;
        }
        if self.doc() {
            let page = self.area().h * 0.9;
            match vk {
                0x26 => return self.scroll(-90.0, -1.0),
                0x28 => return self.scroll(90.0, 1.0),
                0x20 if shift => return self.scroll(-page, -1.0),
                0x20 => return self.scroll(page, 1.0),
                0x24 => return self.go_page(0, false),
                0x23 => return self.go_page(u32::MAX, false),
                0x57 => return self.fit_width(),
                _ => {}
            }
        }
        let a = match vk {
            0x25 if self.video => Act::Skip(if shift { -60 } else { -5 }),
            0x27 if self.video => Act::Skip(if shift { 60 } else { 5 }),
            0x26 if self.video => return self.volume(5.0),
            0x28 if self.video => return self.volume(-5.0),
            0x25 | 0x21 => Act::Prev,
            0x27 | 0x22 => Act::Next,
            0x26 => Act::Zoom(1),
            0x28 => Act::Zoom(-1),
            0x24 => Act::Goto(0),
            0x23 => Act::Goto(self.items.len().saturating_sub(1)),
            0x20 if self.video => Act::Play,
            0x20 if self.anim.is_some() => Act::Tool(Tool::AnimPlay),
            0x20 => Act::Next,
            0x08 => {
                if self.from == Screen::View { return self.browse() } else { Act::Back }
            }
            0x0D => Act::Full,
            0x2E => Act::Delete,
            0x74 => Act::Slideshow,
            0xBB | 0x6B => Act::Zoom(1),
            0xBD | 0x6D => Act::Zoom(-1),
            0xBC if self.video => Act::Step(-1),
            0xBE if self.video => Act::Step(1),
            0xBC => Act::Tool(Tool::AnimStep(-1)),
            0xBE => Act::Tool(Tool::AnimStep(1)),
            0xDB => return self.speed_step(-1),
            0xDD => return self.speed_step(1),
            _ => match vk as u8 {
                b'0' | 0x60 => Act::Fit,
                b'1' | 0x61 => Act::Actual,
                b'F' => Act::Full,
                b'G' => Act::Browse,
                b'I' => Act::Panel(Tab::Info),
                b'T' => Act::Panel(Tab::Tools),
                b'E' if img => Act::Panel(Tab::Edit),
                b'E' => Act::Panel(Tab::Picture),
                b'R' if !img => Act::VRot,
                b'R' => Act::Rot(if shift { -1 } else { 1 }),
                b'H' if img => Act::Flip(true),
                b'V' if img => Act::Flip(false),
                b'C' if img => Act::Crop,
                b'P' if img => Act::Tool(Tool::Pick),
                b'B' if img => Act::StripBar,
                b'M' if !img => Act::Mute,
                b'S' if !img => Act::Panel(Tab::Subs),
                b'P' if !img => Act::Shot,
                b'L' if !img => Act::Loop,
                b'A' if !img => Act::AbSet(0),
                b'B' if !img => Act::AbSet(1),
                b'Z' | b'X' if !img => {
                    let d = self.p.num("sub-delay") + if vk as u8 == b'Z' { -0.1 } else { 0.1 };
                    self.p.set("sub-delay", &format!("{d:.1}"));
                    return self.say(format!("Altyazı gecikmesi: {} sn", fmt_num(d, 1)));
                }
                _ => return,
            },
        };
        self.act(a);
    }
    fn speed_step(&mut self, d: i32) {
        if self.video {
            const S: [i32; 9] = [25, 50, 75, 100, 125, 150, 200, 300, 400];
            let cur = (self.p.num("speed") * 100.0).round() as i32;
            let i = S.iter().position(|s| *s >= cur).unwrap_or(3) as i32;
            self.act(Act::Speed(S[(i + d).clamp(0, 8) as usize]));
        }
    }
}
pub fn vkey(s: Sl) -> (&'static str, &'static str) {
    match s {
        Sl::VBright => ("v_parlaklik", "brightness"),
        Sl::VContrast => ("v_kontrast", "contrast"),
        Sl::VSat => ("v_doygunluk", "saturation"),
        _ => ("v_gama", "gamma"),
    }
}
fn sibling_dir(p: &Path, suffix: &str) -> Result<PathBuf, String> {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = p.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut d = base.join(format!("{stem}{suffix}"));
    let mut n = 2;
    while d.exists() {
        d = base.join(format!("{stem}{suffix} {n}"));
        n += 1;
    }
    std::fs::create_dir_all(&d).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    Ok(d)
}
fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "yayin".into() } else { t }
}
