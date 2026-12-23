//! Uygulama durumu ve komutlar. Çizim: `ui.rs` (görüntüleyici) ve `home.rs` (medya merkezi).
use crate::album::Al;
use crate::dil::tr;
use crate::trf;
use crate::decode::{HdrPix, Info, Pix, Req};
use crate::export::{self, Fmt};
use crate::formats::Kind;
use crate::guvenli::Out;
use crate::gfx::*;
use crate::home::Home;
use crate::items::*;
use crate::library::Store;
use crate::loader::*;
use crate::mpv::Conv;
use crate::player::{Ev, Player};
use crate::shell;
use crate::studyo::{Brush, Ed, Pull, Studio};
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
    Mark,
    Draw,
    Tools,
    Subs,
    Picture,
    Tags,
    Sound,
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
    Eq(u8),
    Balance,
    Pitch,
    // düzenleme (studyo.rs)
    Tint,
    Shadows,
    Lights,
    Sharp,
    Noise,
    Angle,
    Curve(u8),
    MarkSize,
    SpotSize,
    WaterSize,
    WaterAlpha,
    // çizim (cizimui.rs)
    DrawSize,
    DrawFlow,
    DrawCalm,
    DrawInk(u8),
    LayerFlow,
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
    Sleep,
    Device,
    MoveTo,
    CopyTo,
    Rate,
    Batch,
    Album,
    Filter,
    /// Açık albüm ya da etiket.
    Shelf,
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
    /// Süren iş varken kapatma: 0 geri dön, 1 bitince kapat, 2 durdur ve kapat.
    CloseHow(u8),
    JobStop(u64),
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
    UpCheck,
    UpGet,
    UpStop,
    UpRun,
    UpPage,
    UpAuto,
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
    StripBar,
    Full,
    Slideshow,
    Delete,
    Crop,
    CropRatio(u8),
    CropSave,
    Slide(Sl),
    SlReset(Sl),
    Al(Al),
    Ed(Ed),
    Dr(crate::cizimui::Dr),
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
    // düzenleme (duzen.rs)
    Rename,
    Undo,
    Stars(u8),
    /// Izgarada en az bu kadar yıldızlılar.
    RateMin(u8),
    Compare,
    Mark(usize),
    Unpick,
    SelectAll,
    /// Taşı (true) ya da kopyala; son klasörlerdeki sıra.
    SendTo(bool, Option<usize>),
    /// Seçili fotoğrafları bu biçime çevirir; ikinci değer uzun kenarın en büyük boyu (0 özgün).
    Batch(Fmt, u32),
    /// Pencereyi öteki pencerelerin üstünde tutar.
    Pin,
    ExMeta(bool),
    // müzik (muzik.rs)
    /// Yan bölüm: 1 sözler, 2 çalma sırası.
    Side(u8),
    Shuffle,
    SeekTo(i64),
    EqPreset(u8),
    Karaoke,
    Device(usize),
    Sleep(i32),
    TagField(usize),
    TagSave,
    TagReset,
    TagName,
    CoverPick,
    CoverDrop,
    CoverSave,
    LrcPaste,
    LrcOpen,
    LrcSave,
    LrcDrop,
    AudFmt(crate::mpv::Aud),
    AudRate(u32),
    AudOpt(u8),
    AConv,
    AConvAll,
    ACut,
    Measure,
    MeasureSave,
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
    /// Yeni dosya adı.
    Name,
    /// İşaretin yazısı.
    Mark,
    Water,
    /// Hazır ayarın adı.
    Preset,
    /// Yeni albümün adı.
    Album,
    /// Açık albüm ya da etiketin yeni adı.
    AlbumName,
    Tags,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    None,
    Folder(PathBuf),
    List(String),
    /// Bütün kitaplık, çekim tarihine göre.
    Time,
    Album(String),
    Tag(String),
    /// Aynı ve benzer fotoğraflar.
    Alike,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CKey {
    pub path: PathBuf,
    pub page: u32,
    pub develop: bool,
    pub layer: Option<usize>,
}
impl CKey {
    pub fn of(r: &Req) -> CKey {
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
    /// Hangi kutu için hazırlandı; `None` tam çözünürlük.
    max: Option<(u32, u32)>,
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
    /// Kullanıcının çizdiği çerçeve; `r` ufuk açısına sığacak kadar küçüğüdür.
    pub want: R,
    pub ratio: u8,
    /// Ufuk açısı (özgün yönde, derece).
    pub angle: f32,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    None,
    Pan { at: (f32, f32), c: (f32, f32), moved: bool },
    Slide(Sl, R),
    Crop { edge: u8, at: (f32, f32), r0: (f32, f32, f32, f32) },
    Mark(Pull, (f32, f32)),
    Draw,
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
    /// Görünen, tıklanabilen kısım.
    pub r: R,
    /// Kaydırmayla kırpılmamış tam alan.
    pub full: R,
    /// Anahtar (`true`, durum) ya da seçenek (`false`, durum).
    pub on: Option<(bool, bool)>,
    pub act: Act,
    pub tip: String,
}
pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub bad: bool,
    pub undo: bool,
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
    /// Pencerenin bulunduğu ekran.
    pub mon_at: isize,
    /// Yolda olan istekler ve onları yapan işin numarası.
    pending: HashMap<Req, u64>,
    job_no: u64,
    /// Son gezinme anı ve bekletilen komşular (hızlı gezinme).
    stepped: Instant,
    held: bool,
    tick: u64,
    pub mon: (u32, u32),
    pub v: View,
    pub look: crate::duzelt::Look,
    pub sd: Studio,
    pub dr: crate::cizimui::Draw,
    pub ev: f32,
    ev_tex: Option<(CKey, f32, Img, Arc<Pix>)>,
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
    /// Klavye odağı: eylem, aynı eylemden kaçıncı olduğu ve yeri.
    pub kf: Option<(Act, usize, R)>,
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
    // düzenleme
    pub naming: Vec<PathBuf>,
    pub undos: Vec<crate::dosya::Undo>,
    pub undone: Option<crate::dosya::Undo>,
    #[cfg(feature = "arac")]
    pub lost: bool,
    pub rates: crate::duzen::Rates,
    pub book: crate::album::Book,
    /// Son tıklama ya da tuştaki Ctrl ve Shift.
    pub mods: (bool, bool),
    /// Karşılaştırmada sağdaki öğe ve etkin tarafın sağ olup olmadığı.
    pub cmp: Option<usize>,
    /// Karşılaştırmada üçüncü ve dördüncü fotoğraf.
    pub cmp_more: Vec<usize>,
    /// Etkin göz (0 soldaki ilk).
    pub cmp_at: usize,
    pub alike: crate::benzer::Alike,
    pub alike_wait: bool,
    /// Yeniden açılan dosyanın süreceği saniye.
    pub start_from: Option<f64>,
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
    /// Süren iş varken kapatma sorusu ekranda.
    pub ask_close: bool,
    /// Pencere gizlendi, işler bitince program kapanacak.
    pub quit_after: bool,
    /// Ayarların yazılamadığı söylendi; bir sonraki kapatma yine de kapatır.
    pub told: bool,
    /// Yeri değişen dosyaların puanı taşınamadıysa nedeni.
    pub unrated: Option<String>,
    /// Yarım kalan taşımada yeni yerinde kalan dosya.
    pub stuck: Option<PathBuf>,
    /// Pencere şu an gizli mi (main.rs izler).
    pub shy: bool,
    pub want_min: bool,
    pub want_max: bool,
    pub want_full: bool,
    pub pinned: bool,
    pub minimized: bool,
    pub sys_dark: bool,
    pub mu: crate::muzik::Music,
    pub up: crate::guncel::Updater,
    watch: Arc<std::sync::atomic::AtomicU64>,
    /// Hız ölçümü: son gezinme isteğinin zamanı (yalnız BETTER_OLCUM açıkken).
    asked: Option<Instant>,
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
            bg: Pool::new(3, false),
            store: Store::load(&dir),
            rates: crate::duzen::Rates::load(&dir),
            book: crate::album::Book::new(&dir),
            naming: vec![],
            undos: vec![],
            undone: None,
            #[cfg(feature = "arac")]
            lost: false,
            mods: (false, false),
            cmp: None,
            cmp_more: vec![],
            cmp_at: 0,
            alike: Default::default(),
            alike_wait: false,
            start_from: None,
            screen: Screen::View,
            from: Screen::View,
            items: vec![],
            idx: 0,
            dir: 1,
            source: Source::None,
            sort,
            cache: HashMap::new(),
            mon_at: 0,
            pending: HashMap::new(),
            job_no: 0,
            stepped: Instant::now(),
            held: false,
            tick: 0,
            mon,
            v: View::default(),
            look: Default::default(),
            dr: Default::default(),
            sd: Studio::new(st.path.parent().unwrap_or(Path::new("."))),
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
            mu: Default::default(),
            up: Default::default(),
            thumbs: HashMap::new(),
            want: HashSet::new(),
            last_want: HashSet::new(),
            hot: vec![],
            kf: None,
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
            ask_close: false,
            quit_after: false,
            told: false,
            unrated: None,
            stuck: None,
            shy: false,
            want_min: false,
            want_max: false,
            want_full: false,
            pinned: false,
            minimized: false,
            sys_dark: shell::system_dark(),
            watch: Default::default(),
            asked: None,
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
        let n = self.nat()?;
        Some(if self.v.rot % 2 == 1 { (n.1, n.0) } else { n })
    }
    pub fn strip_on(&self) -> bool {
        self.strip && !self.video && self.strip_n().0 > 1 && self.crop.is_none() && self.g.size().1 > 380.0
    }
    /// Görüntünün sığdırıldığı alan.
    pub fn area(&self) -> R {
        let a = self.stage();
        match self.cmp.map_or(1, |_| 2 + self.cmp_more.len()) {
            1 => a,
            2 => r(a.x, a.y, (a.w - 8.0) / 2.0, a.h),
            _ => r(a.x, a.y, (a.w - 8.0) / 2.0, (a.h - 8.0) / 2.0),
        }
    }
    /// Karşılaştırmanın gözleri: ikisi yan yana, üçü ve dördü ikişerli iki sırada.
    pub fn cells(&self) -> Vec<R> {
        let (a, n) = (self.area(), self.cmp.map_or(1, |_| 2 + self.cmp_more.len()));
        (0..n).map(|k| r(a.x + (k % 2) as f32 * (a.w + 8.0), a.y + (k / 2) as f32 * (a.h + 8.0), a.w, a.h)).collect()
    }
    /// Noktanın düştüğü göz.
    fn cell_at(&self, x: f32, y: f32) -> usize {
        let (a, n) = (self.area(), self.cells().len());
        let k = (x > a.right() + 4.0) as usize + 2 * (n > 2 && y > a.bottom() + 4.0) as usize;
        k.min(n - 1)
    }
    fn stage(&self) -> R {
        let (w, h) = self.g.size();
        let pw = self.panel_a * (PANEL + 12.0);
        if self.full {
            return r(0.0, 0.0, w - pw, h);
        }
        let b = if self.crop.is_some() { 124.0 } else if self.strip_on() { STRIP + 24.0 } else { 12.0 };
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
        let nat = self.nat()?;
        let k = self.v.z / self.g.scale;
        let (sx, sy) = (nat.0 / tw * k, nat.1 / th * k);
        let (c, s) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][self.v.rot as usize & 3];
        let (fx, fy) = (if self.v.fh { -1.0 } else { 1.0 }, if self.v.fv { -1.0 } else { 1.0 });
        let m = [sx * c * fx, sx * s * fy, -sy * s * fx, sy * c * fy];
        // Kırpma ekranında ufuk açısı kadar eğilir.
        let (ts, tc) = self.tilt().to_radians().sin_cos();
        let m = [m[0] * tc - m[1] * ts, m[0] * ts + m[1] * tc, m[2] * tc - m[3] * ts, m[2] * ts + m[3] * tc];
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
        self.toast = Some(Toast { text: crate::dil::late(&s.into()).into(), until: Instant::now() + Duration::from_millis(2600), bad: false, undo: false, file: None });
    }
    pub fn oops(&mut self, s: impl Into<String>) {
        self.toast = Some(Toast { text: crate::dil::late(&s.into()).into(), until: Instant::now() + Duration::from_millis(5200), bad: true, undo: false, file: None });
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
                return self.oops(tr("Bu klasörde gösterilebilecek dosya yok", "There are no files to show in this folder"));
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
            return self.say(trf!("Altyazı eklendi: {}", "Subtitles added: {}", it.title));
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
        (self.cmp, self.cmp_at) = (None, 0);
    }
    pub fn open_url(&mut self, u: &str) {
        let u = u.trim().to_string();
        let clean = u.split(['?', '#']).next().unwrap_or("").to_lowercase();
        if [".m3u", ".m3u8", ".pls", ".xspf"].iter().any(|e| clean.ends_with(e)) || clean.contains("get.php") {
            return self.open_list(&u);
        }
        let it = Item::from_url(&u);
        self.play_items(vec![it], 0, tr("Ağ yayını", "Network stream").into());
    }
    pub fn open_list(&mut self, src: &str) {
        self.say(tr("Liste açılıyor…", "Opening the list…"));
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
        self.home.stop = Default::default();
        let stop = self.home.stop.clone();
        let mut d = crate::library::roots();
        d.extend(self.store.dirs.iter().cloned());
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Library(crate::library::scan(&d, &stop))));
    }
    fn leave_media(&mut self) {
        if self.video {
            self.mark();
            self.p.stop();
            self.video = false;
            self.shown = false;
            self.mu.queued = None;
            if let Some(s) = &mut self.mu.fs {
                s.stop();
            }
        }
        self.slideshow = None;
        self.anim = None;
    }
    pub fn mark(&mut self) {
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
        self.stash();
        self.idx = i;
        (self.cmp, self.cmp_at) = (None, 0);
        self.asked = crate::util::measuring().then(Instant::now);
        self.screen = Screen::View;
        self.v = View::default();
        (self.ev, self.page, self.develop, self.layer) = (0.0, if self.items[i].kind.paged() { 0 } else { u32::MAX }, false, None);
        (self.glide, self.acc) = (0.0, 0.0);
        self.ev_tex = None;
        self.anim = None;
        self.crop = None;
        self.picking = false;
        self.menu = None;
        self.gen += 1;
        self.mu.queued = None;
        let it = self.items[i].clone();
        if it.kind.is_image() {
            if self.video {
                self.p.stop();
                self.video = false;
                self.shown = false;
            }
            if self.panel.is_some_and(|t| matches!(t, Tab::Subs | Tab::Picture | Tab::Tags | Tab::Sound)) {
                self.panel = Some(Tab::Info);
            }
            self.unstash();
            self.preload();
            self.after_image();
        } else {
            self.video = true;
            self.shown = false;
            self.buffering = Instant::now();
            let tune = it.kind == Kind::Audio;
            if self.panel.is_some_and(|t| matches!(t, Tab::Edit | Tab::Mark | Tab::Draw) || if tune { matches!(t, Tab::Subs | Tab::Picture) } else { matches!(t, Tab::Tags | Tab::Sound) }) {
                self.panel = Some(Tab::Info);
            }
            let again = self.start_from.take();
            let start = again.or_else(|| self.resume_at(&it));
            let px = self.g.px;
            self.p.start(&self.tx, px, &self.st);
            self.p.open(&it, start);
            if tune {
                self.song_opened();
            } else {
                self.p.set("loop-file", "no");
                // Müziğe özel geçici efektler videoya taşınmaz.
                if self.mu.karaoke || self.mu.pitch != 0.0 {
                    (self.mu.karaoke, self.mu.pitch) = (false, 0.0);
                    self.live_sound();
                }
            }
            if let (Some(s), None) = (start, again) {
                self.say(trf!("Kaldığınız yerden devam ediyor: {}", "Resuming from where you left off: {}", fmt_time(s)));
            }
        }
        if self.slideshow.is_some() {
            self.slideshow = Some(Instant::now() + Duration::from_secs_f64(self.st.num("slayt", 4.0)));
        }
    }
    /// Kaldığı yer. Şarkılar baştan başlar; sesli kitap gibi uzun kayıtlar sürer.
    pub fn resume_at(&self, it: &Item) -> Option<f64> {
        let k = it.key();
        let long = it.kind != Kind::Audio || self.store.seen.get(&k).is_some_and(|s| s.1 > 1200.0);
        self.store.resume(&k).filter(|_| long)
    }
    pub fn step(&mut self, d: i32) {
        if self.cmp.is_some() {
            return self.cmp_step(d);
        }
        let n = self.items.len() as i32;
        if n < 2 {
            return;
        }
        let i = self.idx as i32 + d;
        // Uçlarda sessizce başa dönmek kafa karıştırır; kullanıcıya söyle.
        if i < 0 || i >= n {
            self.say(if i < 0 { tr("Son öğeye geçildi", "Jumped to the last item") } else { tr("Başa dönüldü", "Back to the beginning") });
        }
        let i = i.rem_euclid(n) as usize;
        self.show(i);
        self.dir = d.signum();
        self.stepped = Instant::now();
    }
    fn req(&self, p: &Path) -> Req {
        Req { max: Some(self.mon), ..Req::open(p) }
    }
    fn cur_req(&self) -> Option<Req> {
        let i = self.item()?;
        Some(Req { page: self.page, develop: self.develop, layer: self.layer, ..self.req(&i.path) })
    }
    pub fn ask(&mut self, rq: Req, prio: i32) {
        let e = self.cache.get(&CKey::of(&rq));
        // Küçük bir ekran için hazırlanan ön izleme büyük ekranda yetmez.
        let covers = |r: &Ready, m: (u32, u32)| r.info.full || r.max.map_or(true, |x| x.0 >= m.0 && x.1 >= m.1);
        let have = e.is_some_and(|e| e.err.is_some() || if let Some(m) = rq.max { e.full.is_some() || e.prev.as_ref().is_some_and(|p| covers(p, m)) } else { rq.svg_px == 0 && e.full.is_some() });
        if have {
            return;
        }
        let tag = hash(&rq);
        if self.pending.contains_key(&rq) {
            return self.pool.raise(tag, prio);
        }
        self.job_no += 1;
        let (tx, no) = (self.tx.clone(), self.job_no);
        self.pending.insert(rq.clone(), no);
        self.pool.push(prio, tag, move || {
            let r = load(&rq);
            tx.send(Msg::Image(rq, no, r));
        });
    }
    /// Fotoğraf renkleri ekranın profiline göre çizilir. Profil arka planda okunur, açılışı bekletmez.
    pub fn ask_profile(&self) {
        let (tx, h, on) = (self.tx.clone(), self.hwnd.0 as isize, self.st.num("ekran_rengi", 1.0) > 0.0);
        std::thread::spawn(move || tx.send(Msg::Profile(if on { shell::monitor_profile(h) } else { None })));
    }
    /// Pencerenin bulunduğu ekranın boyu: ön izlemeler buna göre hazırlanır.
    pub fn set_mon(&mut self, m: (u32, u32)) {
        if m != self.mon {
            self.mon = m;
            if self.screen == Screen::View && !self.video && !self.items.is_empty() {
                self.preload();
            }
        }
    }
    /// İlk dosya pencere açılmadan çözülmeye başlar; aynı iş ikinci kez istenmesin.
    /// Adı değişen dosyaların hazır görüntüleri yeni ada geçer, yeniden çözülmez.
    pub fn rekey(&mut self, m: &HashMap<&PathBuf, &PathBuf>) {
        for (a, b) in m {
            let old: Vec<CKey> = self.cache.keys().filter(|k| k.path == **a).cloned().collect();
            for k in old {
                let e = self.cache.remove(&k).unwrap();
                self.cache.insert(CKey { path: (*b).clone(), ..k }, e);
            }
            if let Some(t) = self.thumbs.remove(&*a.to_string_lossy()) {
                self.thumbs.insert(b.to_string_lossy().into_owned(), t);
            }
            self.pending.retain(|r, _| r.path != **a);
            self.rekey_looks(a, b);
        }
        self.meta_req = None;
        self.last_want.clear();
    }
    pub fn adopt(&mut self, rq: Req) {
        self.pending.insert(rq, 0);
    }
    pub fn preload(&mut self) {
        let mut n = self.items.len() as i32;
        let mut v = vec![];
        // Çok sayfalı belgede komşu dosyalar yerine komşu sayfalar hazırlanır.
        let pages = if self.doc() { self.pages() as i32 } else { 0 };
        if let (true, Some(rq)) = (pages > 1, self.cur_req()) {
            for (k, off) in [0, self.dir, -self.dir, self.dir * 2].into_iter().enumerate() {
                let j = self.page as i32 + off;
                if j >= 0 && j < pages {
                    v.push((Req { page: j as u32, ..rq.clone() }, NOW - 10 * k as i32));
                }
            }
            n = 0;
        }
        for (k, off) in [0, self.dir, -self.dir, self.dir * 2, self.dir * 3].into_iter().enumerate() {
            let j = self.idx as i32 + off;
            if j >= 0 && j < n && (k == 0 || self.items[j as usize].kind.is_image()) {
                let p = self.items[j as usize].path.clone();
                v.push((self.req(&p), NOW - 10 * k as i32));
            }
        }
        if self.cmp.is_some() {
            v.truncate(1);
            let (n, at) = (self.items.len() as i32, self.active() as i32);
            v.extend(self.cmp_paths().iter().skip(1).map(|p| (self.req(p), 95)));
            for (k, off) in [self.dir, -self.dir].into_iter().enumerate() {
                let j = at + off;
                if j >= 0 && j < n && self.items[j as usize].kind.is_image() {
                    v.push((self.req(&self.items[j as usize].path), 60 - 10 * k as i32));
                }
            }
        }
        // Tuş basılı tutulurken geride kalan görüntü hazırlanmaz; ekrandaki gelince eklenir.
        self.held = self.stepped.elapsed().as_millis() < 200 && self.cur().is_none();
        if self.held {
            v.retain(|x| x.1 != 80);
        }
        let keep: HashSet<u64> = v.iter().map(|(r, _)| hash(r)).collect();
        self.pool.retain(|t| t == 0 || keep.contains(&t));
        self.pending.retain(|r, _| keep.contains(&hash(r)));
        for (r, p) in v {
            self.ask(r, p);
        }
        self.evict();
    }
    fn evict(&mut self) {
        self.tick += 1;
        let mut near: HashSet<PathBuf> = (-2..=3).filter_map(|o| self.items.get((self.idx as i64 + o * self.dir as i64) as usize)).map(|i| i.path.clone()).collect();
        near.extend(self.cmp_paths());
        let t = self.tick;
        // Açık belgenin yalnızca yakın sayfaları korunur; uzun belgeler belleği doldurmaz.
        let (here, page) = (if self.doc() { self.item().map(|i| i.path.clone()) } else { None }, self.page);
        let is_near = |k: &CKey| near.contains(&k.path) && (here.as_ref() != Some(&k.path) || k.page.abs_diff(page) <= 2);
        for (k, e) in self.cache.iter_mut() {
            if is_near(k) {
                e.used = t;
            }
        }
        let seen = self.cmp_paths();
        // Geçilen görüntülerin tam çözünürlüğü hemen bırakılır, ön izlemesi tutulur.
        for (k, e) in self.cache.iter_mut() {
            if (!seen.contains(&k.path) || here.is_some() && k.page != page) && e.prev.is_some() {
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
            Msg::Image(rq, no, res) => {
                let k = CKey::of(&rq);
                let cur = self.ckey().as_ref() == Some(&k);
                // Vazgeçilen işin iletisi, aynı dosya için sonradan açılan isteği düşürmemeli.
                if self.pending.get(&rq) == Some(&no) {
                    self.pending.remove(&rq);
                }
                match &res {
                    Err(e) if e == crate::sinir::GONE => return,
                    // Komşuyken atlanan ağır dosya; ekrana geldiyse şimdi gerçekten açılır.
                    Err(e) if e == crate::sinir::LATER => {
                        if cur && !self.pending.contains_key(&rq) {
                            self.ask(rq, 100);
                        }
                        return;
                    }
                    _ => {}
                }
                self.tick += 1;
                let used = self.tick;
                match res {
                    Ok(l) => {
                        let Some(img) = self.g.img(&l.tex) else { return self.oops(tr("Görüntü ekran kartına aktarılamadı", "The image couldn't be sent to the graphics card")) };
                        let e = self.cache.entry(k).or_default();
                        e.used = used;
                        e.err = None;
                        let rd = Ready { img, pix: l.pix, hdr: l.hdr, info: l.info, hist: l.hist, ms: l.ms, max: rq.max };
                        if rq.max.is_some() { e.prev = Some(rd) } else { e.full = Some(rd) }
                        if cur {
                            self.ev_tex = None;
                            self.after_image();
                            if self.held || self.doc() && rq.max.is_some() {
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
                            self.oops(tr("Bu RAW verisi işlenemedi, önizleme gösteriliyor", "This RAW data couldn't be developed; showing the preview"));
                        }
                    }
                }
            }
            Msg::Profile(p) => self.g.set_profile(p.as_deref()),
            Msg::Variants(k, v) => {
                if self.video && self.p.key == k {
                    self.p.variants = v;
                }
            }
            // Ekrandan çıktığı için bırakılan küçük resim; yeniden görünürse yeniden istenir.
            Msg::Thumb(_, Err(e)) if e == crate::sinir::GONE => {}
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
            Msg::Song(p, s) => self.on_song(p, s),
            Msg::Wave(p, w) => {
                if let Some(q) = self.mu.wave.as_mut().filter(|q| q.0 == p) {
                    q.1 = w.ok().map(Arc::new);
                }
            }
            Msg::Index(m) => {
                self.mu.tags.extend(m);
                if self.screen == Screen::Home {
                    self.build_rows();
                }
            }
            Msg::Edited(p, r) => self.on_edited(p, r),
            Msg::Loud(p, v) => self.mu.loud = Some((p, v)),
            Msg::Update(s, auto) => self.on_update(s, auto),
            Msg::Media(k) => {
                use crate::smtc::Key;
                match k {
                    Key::Play(on) if on != self.p.flag("pause") => {}
                    Key::Play(_) => self.media_key(1, Act::Play),
                    Key::Next => self.media_key(1, Act::Next),
                    Key::Prev => self.media_key(1, Act::Prev),
                    Key::Seek(t) => self.p.seek(t),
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
                // Yarıda kesilen tarama eldeki kitaplığı eksiltmez.
                if l.stopped && (self.home.scanned || self.home.again) {
                    if self.home.again {
                        self.scan_library();
                    }
                    return;
                }
                self.home.scanned = true;
                self.home.lib = l;
                self.index_music();
                let v = std::mem::take(&mut self.home.lib.photos);
                self.index_shots(&v);
                self.home.lib.photos = v;
                self.build_rows();
                if self.home.again {
                    self.scan_library();
                }
            }
            Msg::Playlist(src, r) => match r {
                Ok(p) => {
                    let one = p.items.len() == 1;
                    self.toast = None;
                    let _ = self.store.add_list(&p.name, &src);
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
                let mut blocked = false;
                if self.jobs.is_empty() {
                    self.ask_close = false;
                    if self.quit_after {
                        // Hata olduysa pencere geri gelir ve nedeni gösterir.
                        self.quit_after = false;
                        if r.is_ok() && self.unrated.is_none() {
                            self.leave();
                            blocked = !self.quit;
                        }
                    }
                }
                match r {
                    Err(e) if e == crate::guvenli::STOPPED => self.say(e),
                    Ok((t, f)) => self.toast = Some(Toast { text: t, until: Instant::now() + Duration::from_secs(5), bad: false, undo: false, file: f }),
                    Err(e) => self.oops(e),
                }
                if let Some(u) = self.undone.take() {
                    self.remember(u);
                }
                self.after_move();
                if blocked && self.told {
                    self.unsaved();
                }
            }
            Msg::Look(f) => self.on_look(*f),
            Msg::Kept(k) => self.kept(*k),
            Msg::Shots(s, a, b) => self.on_shots(s, a, b),
            Msg::ShotsDone => self.on_shots_done(),
            Msg::Alike(g) => self.on_alike(g),
            Msg::Did(d) => self.did(d),
            Msg::Opened(v) => {
                self.toast = None;
                self.opened(v)
            }
            Msg::Hdr(rq, ev, p) => {
                self.ev_busy = false;
                let k = CKey::of(&rq);
                if self.ckey().as_ref() == Some(&k) {
                    if let Some(i) = upload(&p).ok().and_then(|t| self.g.img(&t)) {
                        self.ev_tex = Some((k, ev, i, Arc::new(p)));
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
            self.pending.retain(|r, _| !changed.contains(&r.path));
            self.meta_req = None;
            self.last_want.clear(); // silinen küçük resimler yeniden istensin
            for p in changed.iter().filter(|p| self.mu.songs.contains_key(*p)).cloned().collect::<Vec<_>>() {
                self.read_song(&p);
            }
        }
        let at = cur.as_ref().and_then(|c| v.iter().position(|i| &i.path == c));
        match at {
            Some(i) => {
                self.items = v;
                self.idx = i;
                self.home.dirty = true;
                self.requeue();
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
                    if self.mu.karaoke {
                        self.live_sound(); // mono parçada karaoke susturur, orada atlanır
                    }
                    self.requeue();
                    self.now_playing();
                }
                Ev::Shown => {
                    self.shown = true;
                }
                Ev::Next => self.advanced(),
                Ev::Ended if self.music() => {
                    self.mark();
                    self.song_ended();
                }
                Ev::Ended => {
                    self.mark();
                    let next_media = self.items.get(self.idx + 1).is_some_and(|i| i.kind.is_media());
                    if self.video && next_media && self.st.num("siradaki", 1.0) > 0.0 && self.p.str("loop-file") != "inf" {
                        let i = self.idx + 1;
                        self.show(i);
                    }
                }
                Ev::ShotFailed(e) => self.oops(trf!("Kare kaydedilemedi: {e}", "The frame couldn't be saved: {e}")),
                Ev::Failed(e) => {
                    if self.video {
                        let u = self.item().is_some_and(|i| i.url);
                        self.shown = false;
                        self.oops(if u { tr("Yayına ulaşılamadı. Adres kapalı ya da geçici olarak erişilemiyor olabilir.", "The stream couldn't be reached. The address may be closed or temporarily unavailable.").into() } else { trf!("Dosya oynatılamadı: {e}", "The file couldn't be played: {e}") });
                    }
                }
            }
        }
        if self.video && self.last_mark.elapsed().as_secs() >= 10 && !self.p.flag("pause") {
            self.mark();
        }
        self.check_sleep();
        if self.video && self.p.loaded {
            let (on, pos, dur) = (!self.p.flag("pause"), self.p.num("time-pos"), self.p.num("duration"));
            if let Some(s) = &mut self.mu.fs {
                s.sync(on, pos, dur);
            }
        }
        any
    }

    // ---------------------------------------------------------------- zaman ilerletme
    /// Durağan değilse true döner (yeni kare gerekir).
    pub fn advance(&mut self) -> bool {
        let now = Instant::now();
        let mut more = false;
        if self.asked.is_some() && self.entry().is_some_and(|e| e.best().is_some() || e.err.is_some()) {
            let ms = self.asked.take().unwrap().elapsed().as_secs_f64() * 1000.0;
            eprintln!("gezinme {ms:.1} {}", self.item().map_or("", |i| &i.title));
        }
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
            self.look_update();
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
        if let Some(s) = self.shown_look() {
            return Some(&s.img);
        }
        if let Some(i) = self.anim.as_ref().and_then(|a| a.img.as_ref()) {
            return Some(i);
        }
        if self.ev != 0.0 {
            if let Some((_, _, i, _)) = &self.ev_tex {
                return Some(i);
            }
        }
        self.cur().map(|c| &c.img)
    }
    /// Düzenlemenin uygulanacağı pikseller; HDR pozlaması henüz hazır değilse `None`.
    pub fn base_pix(&self) -> Option<Arc<Pix>> {
        if let Some(f) = self.anim.as_ref().and_then(|a| a.frames.get(a.cur)) {
            return Some(Arc::new(copy_pix(&f.0)));
        }
        let c = self.cur()?;
        if self.ev != 0.0 && c.hdr.is_some() {
            return self.ev_tex.as_ref().filter(|t| t.1 == self.ev).map(|t| t.3.clone());
        }
        Some(c.pix.clone())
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
        if self.video && self.panel == Some(Tab::Info) || !self.jobs.is_empty() || self.url.is_some() || self.home.search_on || self.mu.focus.is_some() {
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
        // Karşılaştırmada sağ yarıdaki nokta soldaki eşine çevrilir.
        let (a, c) = (self.area(), self.cells()[self.cell_at(at.0, at.1)]);
        let at = (at.0 - c.x + a.x, at.1 - c.y + a.y);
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
        self.kind().paged() && !self.video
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
        if self.kind() == Kind::Pdf { self.g.scale } else { 1.0 }
    }
    /// Sayfaya gider; `end` ise sayfanın altından, değilse üstünden başlar.
    pub fn go_page(&mut self, n: u32, end: bool) {
        let n = n.min(self.pages().max(1) - 1);
        self.dir = if n >= self.page { 1 } else { -1 };
        self.turn_to(false, |s| s.page = n);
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
                return self.say(if d > 0 { tr("Son sayfadasınız", "You're on the last page") } else { tr("İlk sayfadasınız", "You're on the first page") });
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
            self.say(if d > 0 { tr("Son sayfadasınız", "You're on the last page") } else { tr("İlk sayfadasınız", "You're on the first page") });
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
    pub fn job(&mut self, title: &str, f: impl FnOnce(&Tx, u64) -> Result<(String, Option<PathBuf>), String> + Send + 'static) {
        self.gen += 1;
        let id = self.gen + (1 << 40);
        self.jobs.push(JobUi { id, title: title.into(), p: -1.0 });
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            crate::guvenli::enter(id);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&tx, id)));
            crate::guvenli::leave();
            tx.send(Msg::Done(id, r.unwrap_or_else(|_| Err(tr("İşlem beklenmedik biçimde durdu", "The task stopped unexpectedly").into()))));
        });
    }
    /// Düzenlemeler uygulanmış tam çözünürlüklü görüntüyü üretir (arka planda çağrılır).
    pub fn recipe(&self) -> Option<impl Fn() -> Result<Pix, String> + Send + 'static> {
        let mut rq = self.cur_req()?;
        rq.max = None;
        let nat = self.cur()?.info.nat;
        if rq.svg_px == 0 && matches!(self.kind(), Kind::Svg | Kind::Meta) {
            rq.svg_px = nat.0.max(nat.1).max(2048);
        }
        let (mut look, ev, turn) = (self.look.clone(), self.ev, self.facing());
        if let Some(g) = self.crop_geo() {
            look.geo = g;
        }
        let frame = self.anim.as_ref().and_then(|a| a.frames.get(a.cur)).map(|f| copy_pix(&f.0));
        let frame = std::sync::Mutex::new(frame);
        Some(move || {
            let taken = frame.lock().unwrap().take();
            let p = match taken {
                Some(p) => p,
                None => {
                    let o = crate::decode::decode(&rq)?;
                    match (&o.hdr, ev != 0.0) {
                        (Some(h), true) => crate::decode::tonemap(h, ev),
                        _ => Arc::try_unwrap(o.pix).unwrap_or_else(|a| Pix { w: a.w, h: a.h, data: a.data.clone(), opaque: a.opaque }),
                    }
                }
            };
            crate::studyo::finish(p, &look, turn)
        })
    }
    /// Kaydedilecek yeri sorar. `src` özgün dosyadır; onun yerine kopya yazılmaz.
    pub fn ask_save(&mut self, src: &Path, suggest: &Path, label: &str, ext: &str) -> Option<Out> {
        let dst = shell::save_dialog(self.hwnd, suggest, label, ext)?;
        if crate::guvenli::same_file(&dst, src) {
            self.oops(tr("Özgün dosyanın üzerine yazılamaz; başka bir ad seçin", "The original file can't be overwritten; choose another name"));
            return None;
        }
        Some(Out::at(&dst))
    }
    /// Kopyaya çekim bilgileri yazılacak mı? Bir yeri örtülen fotoğrafta hiçbir üst veri taşınmaz.
    pub fn keeps(&self, f: Fmt) -> bool {
        self.keeps_any(f) && !self.look.hides()
    }
    pub fn keeps_any(&self, f: Fmt) -> bool {
        self.st.num("cekim_bilgisi", 1.0) > 0.0 && matches!(f, Fmt::Jpeg | Fmt::Png | Fmt::Webp)
    }
    fn save_as(&mut self, suffix: &str, f: Fmt, q: f32, scale: u32) {
        let (Some(i), Some(rec)) = (self.item().cloned(), self.recipe()) else { return self.oops(tr("Görüntü henüz hazır değil", "The image isn't ready yet")) };
        let Some(dst) = self.ask_save(&i.path, &sibling(&i.path, suffix, f.ext()), f.label(), f.ext()) else { return };
        let (keep, kept) = (self.keeps(f), self.kept_key());
        self.job(tr("Dışa aktarılıyor", "Exporting"), move |tx, _| {
            let mut p = rec()?;
            if scale < 100 {
                p = crate::decode::shrink(&p, (p.w * scale / 100).max(1), (p.h * scale / 100).max(1));
            }
            let x = if keep { export::carry_exif(&i.path, p.w, p.h) } else { None };
            let dst = export::save_with(&p, &dst, f, q, x.as_deref())?;
            kept.into_iter().for_each(|k| tx.send(Msg::Kept(Box::new(k))));
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((trf!("Kaydedildi: {}, {}×{}, {}", "Saved: {}, {}×{}, {}", file_name(&dst), p.w, p.h, fmt_size(n)), Some(dst)))
        });
    }
    /// Özgün dosyanın yanına kopya yazar; hiçbir dosyanın üzerine yazmaz.
    fn beside(&mut self, title: &str, suffix: &str, ext: &str, f: impl FnOnce(&Path) -> Result<(Vec<u8>, String), String> + Send + 'static) {
        let Some(i) = self.item().cloned() else { return };
        let out = Out::beside(&i.path, suffix, ext);
        self.job(title, move |_, _| {
            let (d, note) = f(&i.path)?;
            let dst = out.write(&d).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))?;
            Ok((trf!("{} oluşturuldu{note}", "{} created{note}", file_name(&dst)), Some(dst)))
        });
    }
    fn tool(&mut self, t: Tool) {
        let Some(it) = self.item().cloned() else { return };
        let p = it.path.clone();
        if self.look.hides() && !(self.doc() && t == Tool::PagesAll) && matches!(t, Tool::Strip | Tool::RawJpeg | Tool::LayerSave | Tool::SvgPng(_) | Tool::SvgCopy | Tool::PagesAll | Tool::FramesAll | Tool::AnimMp4) {
            return self.oops(tr("Bu araç özgün dosyadan çalışır, örttüğünüz yerler görünür kalırdı. “Kopyasını kaydet”i kullanın.", "This tool works from the original file, so the areas you covered would stay visible. Use “Save a copy”."));
        }
        match t {
            Tool::Strip => self.beside(tr("Bilgiler temizleniyor", "Removing info"), tr("-temiz", "-clean"), &ext_of(&p), |p| {
                let b = crate::decode::read_file(p)?;
                let o = export::strip_metadata(&b)?;
                let n = b.len() - o.len().min(b.len());
                Ok((o, trf!(", {} kişisel bilgi silindi", ", {} of personal info removed", fmt_size(n as u64))))
            }),
            Tool::Under(kb) => {
                let Some(rec) = self.recipe() else { return };
                let keep = self.keeps(Fmt::Jpeg);
                self.beside(tr("Küçültülüyor", "Reducing size"), &format!("-{}", if kb >= 1000 { format!("{}MB", kb / 1000) } else { format!("{kb}KB") }), "jpg", move |p| {
                    let (d, q, s) = export::jpeg_under(&rec()?, kb as usize * 1000, keep.then_some(p))?;
                    let n = d.len() as u64;
                    Ok((d, trf!(", {}, {}×{}, kalite %{:.0}", ", {}, {}×{}, quality {:.0}%", fmt_size(n), s.0, s.1, q * 100.0)))
                })
            }
            Tool::Trim => {
                let Some(rec) = self.recipe() else { return };
                self.beside(tr("Kenarlar kırpılıyor", "Trimming edges"), tr("-kırpılmış", "-cropped"), "png", move |_| {
                    let p = rec()?;
                    let (x, y, w, h) = export::trim_box(&p).ok_or(tr("Görüntü tümüyle saydam", "The image is fully transparent"))?;
                    if (w, h) == (p.w, p.h) {
                        return Err(tr("Kırpılacak saydam kenar yok", "There are no transparent edges to trim").into());
                    }
                    Ok((export::encode(&export::crop(&p, x, y, w, h), Fmt::Png, 1.0)?, format!(", {w}×{h}")))
                })
            }
            Tool::Ico => {
                let Some(rec) = self.recipe() else { return };
                self.beside(tr("Simge hazırlanıyor", "Preparing icon"), "", "ico", move |_| Ok((export::ico(&rec()?)?, String::new())))
            }
            Tool::SvgPng(px) => self.beside(tr("PNG hazırlanıyor", "Preparing PNG"), &format!("-{px}px"), "png", move |p| {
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
                Ok(s) if shell::copy_text(self.hwnd, &s) => self.say(tr("SVG kodu kopyalandı", "SVG code copied")),
                _ => self.oops(tr("SVG kodu okunamadı (sıkıştırılmış olabilir)", "The SVG code couldn't be read (it may be compressed)")),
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
                    self.say(tr("RAW verisi işleniyor…", "Developing the RAW data…"));
                }
            }
            Tool::Layer(l) => self.set_variant(self.page, self.develop, l),
            Tool::LayerSave => self.beside(tr("Katman kaydediliyor", "Saving layer"), &trf!("-katman{}", "-layer{}", self.layer.map_or(0, |l| l + 1)), "png", {
                let l = self.layer;
                move |p| {
                    let o = crate::decode::decode(&Req { layer: l, ..Req::full(p) })?;
                    Ok((export::encode(&o.pix, Fmt::Png, 1.0)?, String::new()))
                }
            }),
            Tool::PagesAll => {
                let (n, looks) = (self.cur().map_or(1, |c| c.info.pages), self.page_looks());
                self.job(tr("Sayfalar kaydediliyor", "Saving pages"), move |tx, id| {
                    let dir = sibling_dir(&p, tr("-sayfalar", "-pages"))?;
                    for i in 0..n {
                        let o = crate::decode::decode(&Req { page: i, ..Req::full(&p) })?;
                        let q = match looks.get(&i) {
                            Some(l) => Arc::new(crate::studyo::finish(own_pix(o.pix), l, (0, false, false))?),
                            None => o.pix,
                        };
                        export::save(&q, &dir.join(trf!("sayfa-{:03}.png", "page-{:03}.png", i + 1)), Fmt::Png, 1.0)?;
                        tx.send(Msg::Progress(id, (i + 1) as f32 / n as f32));
                    }
                    Ok((trf!("{n} sayfa kaydedildi", "{n} pages saved"), Some(dir)))
                });
            }
            Tool::FramesAll => self.job(tr("Kareler kaydediliyor", "Saving frames"), move |_, _| {
                let dir = sibling_dir(&p, tr("-kareler", "-frames"))?;
                let mut n = 0;
                let mut bad = None;
                crate::decode::frames(&p, |f, _| {
                    n += 1;
                    bad = export::save(&f, &dir.join(trf!("kare-{n:04}.png", "frame-{n:04}.png")), Fmt::Png, 1.0).err();
                    bad.is_none()
                })?;
                bad.map_or(Ok((trf!("{n} kare kaydedildi", "{n} frames saved"), Some(dir))), Err)
            }),
            Tool::FrameSave => {
                let n = self.anim.as_ref().map_or(0, |a| a.cur) + 1;
                self.save_as(&trf!("-kare{n}", "-frame{n}"), Fmt::Png, 1.0, 100)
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
            Tool::RawJpeg => self.beside(tr("Önizleme çıkarılıyor", "Extracting preview"), tr("-önizleme", "-preview"), "jpg", |p| {
                let b = crate::decode::read_file(p)?;
                let (j, w, h) = crate::decode::embedded_jpeg(&b).ok_or(tr("Bu dosyada gömülü önizleme yok", "This file has no embedded preview"))?;
                let end = j.windows(2).enumerate().skip(4).filter(|(_, w)| *w == [0xFF, 0xD9]).map(|(i, _)| i + 2).next_back().unwrap_or(j.len());
                Ok((j[..end].to_vec(), format!(", {w}×{h}")))
            }),
            Tool::Bg(b) => self.st.set("zemin", b),
            Tool::Quick(f) => {
                let Some(rec) = self.recipe() else { return };
                let (q, keep) = (self.ex_q, self.keeps(f));
                let page = if self.doc() { trf!("-sayfa-{}", "-page-{}", self.page + 1) } else { String::new() };
                self.beside(tr("Dönüştürülüyor", "Converting"), &page, f.ext(), move |src| {
                    let p = rec()?;
                    let x = if keep { export::carry_exif(src, p.w, p.h) } else { None };
                    let d = export::encode_with(&p, f, q, x.as_deref())?;
                    let n = d.len() as u64;
                    Ok((d, format!(", {}", fmt_size(n))))
                })
            }
            Tool::Pick => {
                self.picking = !self.picking;
                self.sd.brush = Brush::None;
            }
            Tool::Wallpaper => {
                let native = matches!(it.kind, Kind::Jpeg | Kind::Png) && !self.edited();
                if native {
                    if shell::wallpaper(&p) { self.say(tr("Duvar kâğıdı değiştirildi", "Wallpaper changed")) } else { self.oops(tr("Duvar kâğıdı değiştirilemedi", "The wallpaper couldn't be changed")) }
                } else if let Some(rec) = self.recipe() {
                    let dst = self.st.path.with_file_name("duvar-kagidi.png");
                    self.job(tr("Duvar kâğıdı hazırlanıyor", "Preparing wallpaper"), move |_, _| {
                        export::save(&rec()?, &dst, Fmt::Png, 1.0)?;
                        if shell::wallpaper(&dst) { Ok((tr("Duvar kâğıdı değiştirildi", "Wallpaper changed").into(), None)) } else { Err(tr("Duvar kâğıdı değiştirilemedi", "The wallpaper couldn't be changed").into()) }
                    });
                }
            }
            Tool::Print => self.print(),
            Tool::OpenWith => shell::open_with(self.hwnd, &p),
            Tool::Reveal => shell::reveal(&p),
            Tool::CopyPath => {
                if shell::copy_text(self.hwnd, &it.key()) {
                    self.say(if it.url { tr("Adres kopyalandı", "Address copied") } else { tr("Dosya yolu kopyalandı", "File path copied") });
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
        // RAW geliştirme aynı fotoğraftır; sayfa ve katman başka bir görüntüdür.
        self.turn_to(page == self.page && layer == self.layer, |s| (s.page, s.develop, s.layer) = (page, develop, layer));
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
            return self.oops(tr("Canlı yayın dönüştürülemez. Kayıtlı bir videoda deneyin.", "Live streams can't be converted. Try a saved video."));
        }
        let range = match self.p.ab {
            (Some(a), Some(b)) if b > a + 0.05 => Some((a, b)),
            _ => None,
        };
        if range.is_none() && matches!(k, Conv::Lossless) {
            return self.oops(tr("Önce A ve B noktalarını işaretleyin", "Mark points A and B first"));
        }
        if k == Conv::Gif && range.map_or(self.p.num("duration"), |r| r.1 - r.0) > 60.0 {
            return self.oops(tr("GIF için en fazla 60 saniyelik bir aralık seçin (A ve B noktaları)", "For a GIF, choose a range of at most 60 seconds (points A and B)"));
        }
        let (suf, ext) = match k {
            Conv::Mp4 => (if h > 0 { format!("-{h}p") } else { tr("-dönüştürülmüş", "-converted").into() }, "mp4".to_string()),
            Conv::Gif => ("".into(), "gif".into()),
            Conv::Mp3 => ("".into(), "mp3".into()),
            Conv::Lossless => (tr("-kesit", "-clip").into(), "mkv".into()),
        };
        let base = if it.url { shell::save_dir().join(format!("{}.x", safe_name(&it.title))) } else { it.path.clone() };
        let Some(dst) = self.ask_save(&it.path, &sibling(&base, &suf, &ext), &ext.to_uppercase(), &ext) else { return };
        self.job([tr("MP4 hazırlanıyor", "Preparing MP4"), tr("GIF hazırlanıyor", "Preparing GIF"), tr("Ses ayrılıyor", "Extracting audio"), tr("Kesiliyor", "Cutting")][k as usize], move |tx, id| {
            let dst = crate::mpv::convert(&it.path, &dst, k, range, h as u32, kbps.max(500) as u32, |p| tx.send(Msg::Progress(id, p)))?;
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((trf!("Kaydedildi: {}, {}", "Saved: {}, {}", file_name(&dst), fmt_size(n)), Some(dst)))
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
            Act::Close => self.try_quit(),
            Act::CloseHow(n) => {
                self.ask_close = false;
                match n {
                    1 => {
                        self.quit_after = true;
                        if self.video {
                            self.p.set("pause", "yes");
                        }
                        if self.jobs.is_empty() {
                            self.leave();
                        }
                    }
                    2 => self.leave(),
                    _ => {}
                }
            }
            Act::JobStop(id) => {
                crate::guvenli::cancel(id);
                if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                    (j.title, j.p) = (tr("Durduruluyor", "Stopping").into(), -1.0);
                }
            }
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
                    if matches!(self.ask_for, Ask::Mark | Ask::Water | Ask::Preset) {
                        if !self.ed_text(self.ask_for, &f.text) {
                            self.url = Some(f);
                        }
                    } else if matches!(self.ask_for, Ask::Album | Ask::AlbumName | Ask::Tags) {
                        let a = self.ask_for;
                        if !self.al_text(a, &f.text) {
                            self.url = Some(f);
                        }
                    } else if self.ask_for == Ask::Name {
                        if !self.rename_to(f.text.trim_end()) {
                            self.url = Some(f);
                        }
                    } else if self.ask_for == Ask::Page {
                        match f.text.trim().parse::<u32>() {
                            Ok(n) if n >= 1 && n <= self.pages() => self.go_page(n - 1, false),
                            _ => {
                                self.oops(trf!("1 ile {} arasında bir sayfa yazın", "Enter a page between 1 and {}", self.pages()));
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
                        self.oops(tr("Geçerli bir adres girin (https://, rtsp://, udp://…)", "Enter a valid address (https://, rtsp://, udp://…)"));
                        self.url = Some(f);
                    }
                }
            }
            Act::UrlCancel => self.url = None,
            Act::AddFolder => {
                if let Some(d) = shell::open_dialog(self.hwnd, shell::Pick::Folder) {
                    if let Err(e) = self.store.add_dir(&d) {
                        return self.oops(trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"));
                    }
                    self.scan_library();
                    self.home.again = true;
                    self.home.stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    self.say(tr("Klasör kitaplığa eklendi, taranıyor…", "Folder added to the library, scanning…"));
                }
            }
            Act::DropDir(i) => {
                if i < self.store.dirs.len() {
                    let d = self.store.dirs[i].clone();
                    if let Err(e) = self.store.remove_dir(&d) {
                        return self.oops(trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"));
                    }
                    self.scan_library();
                    self.home.again = true;
                    self.home.stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    self.say(trf!("{} kitaplıktan çıkarıldı, dosyalar yerinde duruyor", "{} removed from the library; the files stay where they are", file_name(&d)));
                }
            }
            Act::Rescan => {
                self.scan_library();
                self.say(tr("Klasörler taranıyor…", "Scanning folders…"));
            }
            Act::ClearSeen => {
                // İlk basış sorar, ikincisi siler.
                if !std::mem::replace(&mut self.home.sure, true) {
                    return;
                }
                self.home.sure = false;
                if let Err(e) = self.store.clear_seen() {
                    return self.oops(trf!("Geçmiş temizlenemedi: {e}", "The history couldn't be cleared: {e}"));
                }
                self.build_rows();
                self.say(tr("İzleme geçmişi temizlendi", "Watch history cleared"));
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
            Act::Next if self.music() => self.music_step(1),
            Act::Prev if self.music() => self.music_step(-1),
            Act::Next => self.turn(1),
            Act::Prev => self.turn(-1),
            Act::Goto(i) if self.cmp.is_some() => self.cmp_set(i),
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
                self.snap(0);
                // Ayna açıkken de ekranda beklenen yöne dönsün.
                let d = if self.v.fh != self.v.fv { -d } else { d };
                self.v.rot = (self.v.rot as i32 + d).rem_euclid(4) as u8;
                self.v.fit = true;
                self.v.snap = true;
                self.crop = None;
            }
            Act::Flip(h) => {
                self.snap(0);
                self.crop = None;
                if h { self.v.fh = !self.v.fh } else { self.v.fv = !self.v.fv }
            }
            Act::ResetEdit => {
                self.snap(0);
                self.look = Default::default();
                (self.sd.sel, self.crop) = (None, None);
                self.ev = 0.0;
                (self.v.rot, self.v.fh, self.v.fv) = (0, false, false);
                self.v.fit = true;
                self.v.snap = true;
            }
            Act::Ed(e) => self.ed(e),
            Act::Dr(d) => self.draw_act(d),
            Act::Al(a) => self.al(a),
            Act::SaveRot => {
                if !self.look.is_zero() {
                    return self.oops(tr("Yalnız yön değişikliği dosyaya yazılabilir; diğer düzenlemeler için kopya kaydedin", "Only an orientation change can be written to the file; save a copy for other edits"));
                }
                let Some(p) = self.item().map(|i| i.path.clone()) else { return };
                let r = crate::decode::read_file(&p).and_then(|b| {
                    let cur = crate::decode::read_exif(&b).map(|e| crate::decode::exif_orient(&e)).unwrap_or(1);
                    export::jpeg_set_orientation(&b, export::compose_orientation(cur, self.v.rot, self.v.fh, self.v.fv))
                });
                match r.and_then(|b| write_atomic(&p, &b).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))) {
                    Ok(()) => {
                        self.cache.retain(|k, _| k.path != p);
                        self.thumbs.remove(&*p.to_string_lossy());
                        self.meta_req = None;
                        self.forget_look();
                        let i = self.idx;
                        self.show(i);
                        self.say(tr("Yön kaydedildi, kalite kaybı yok", "Orientation saved with no quality loss"));
                    }
                    Err(e) => self.oops(e),
                }
            }
            Act::Panel(t) => {
                self.mu.focus = None;
                if self.panel == Some(t) {
                    self.panel = None;
                } else {
                    self.panel = Some(t);
                    self.last_tab = t;
                    self.panel_y = 0.0;
                }
            }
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
            Act::Rename => self.ask_name(),
            Act::Undo => self.undo(),
            Act::Stars(n) => self.rate(n),
            Act::RateMin(n) => {
                self.home.stars = n;
                self.home.dirty = true;
            }
            Act::Compare => self.compare(),
            Act::Mark(i) => {
                let (_, shift) = std::mem::take(&mut self.mods);
                self.select(i, shift)
            }
            Act::Unpick => self.home.sels.clear(),
            Act::SelectAll => self.select_all(),
            Act::SendTo(mv, at) => self.send_to(mv, at),
            Act::ExMeta(on) => self.st.set("cekim_bilgisi", on as u8),
            Act::Crop => self.toggle_crop(),
            Act::CropRatio(n) => {
                if let Some(c) = self.crop.as_mut() {
                    c.ratio = n;
                }
                self.crop_fit_ratio();
            }
            Act::CropSave => {
                let f = if matches!(self.kind(), Kind::Png | Kind::Svg | Kind::Webp | Kind::Gif) { Fmt::Png } else { Fmt::Jpeg };
                self.save_as(tr("-kırpılmış", "-cropped"), f, 0.95, 100);
                self.crop = None;
                self.v.fit = true;
            }
            Act::SlReset(s) => {
                let t = self.sl_default(s);
                self.slide(s, t, true);
            }
            Act::ExFmt(f) => self.ex_fmt = f,
            Act::ExScale(s) => self.ex_scale = s,
            Act::Export => self.save_as(tr("-kopya", "-copy"), self.ex_fmt, self.ex_q, self.ex_scale),
            Act::Tool(t) => self.tool(t),
            Act::Menu(m) => {
                // Tuşla açılan klasör ve puan menüleri ortada çıkar.
                let (w, h) = self.g.size();
                let at = if matches!(m, Menu::MoveTo | Menu::CopyTo | Menu::Batch | Menu::Album) && !self.inside_bar() { (w / 2.0, h - 70.0) } else { self.mouse };
                self.menu = if had == Some(m) { None } else { Some((m, at.0, at.1)) };
                self.menu_sel = -1;
                if m == Menu::Filter {
                    self.dates_here();
                }
            }
            Act::SortBy(s) => {
                self.sort = s;
                self.st.set("siralama", s as u8);
                let cur = self.item().map(|i| i.path.clone());
                if matches!(self.source, Source::Folder(_)) {
                    sort(&mut self.items, s);
                    self.idx = cur.and_then(|c| self.items.iter().position(|i| i.path == c)).unwrap_or(0);
                    self.home.dirty = true;
                    self.requeue();
                }
            }
            Act::Theme(t) => {
                self.st.set("tema", t);
                self.apply_theme();
            }
            Act::Register => match std::env::current_exe().map_err(|e| e.to_string()).and_then(|e| shell::register("Software", &e)) {
                Ok(()) => {
                    shell::exec(self.hwnd, "open", "ms-settings:defaultapps?registeredAppUser=Better");
                    self.say(tr("Açılan Windows ayarlarından Better'ı seçin", "Choose Better in the Windows settings that just opened"));
                }
                Err(e) => self.oops(trf!("Kayıt yapılamadı: {e}", "Registration failed: {e}")),
            },
            Act::Batch(f, max) => self.batch(f, max),
            Act::Pin => {
                self.pinned = !self.pinned;
                shell::set_topmost(self.hwnd, self.pinned);
                self.say(if self.pinned { tr("Pencere hep üstte kalacak", "The window will stay on top") } else { tr("Pencere artık üstte tutulmuyor", "The window no longer stays on top") });
            }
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
                    self.say(trf!("Altyazı eklendi: {}", "Subtitles added: {}", file_name(&f)));
                }
            }
            Act::Set(k, v) => {
                self.st.set(k, v);
                self.live_opts();
                self.requeue();
                if k == "dil" {
                    crate::dil::set(v as u8);
                    self.home.dirty = true;
                }
                if k == "ekran_rengi" {
                    self.ask_profile();
                }
            }
            Act::Speed(s) => {
                self.p.set("speed", &format!("{:.2}", s as f64 / 100.0));
                self.say(trf!("Hız: {}×", "Speed: {}×", fmt_num(s as f64 / 100.0, 2)));
            }
            Act::Loop if self.music() => {
                let n = (self.st.num("tekrar", 0.0) as i32 + 1) % 3;
                self.st.set("tekrar", n);
                self.p.set("loop-file", if n == 2 { "inf" } else { "no" });
                self.say([tr("Tekrar kapalı", "Repeat off"), tr("Liste tekrarlanacak", "The list will repeat"), tr("Bu şarkı tekrarlanacak", "This song will repeat")][n as usize]);
                self.requeue();
            }
            Act::Loop => {
                let on = self.p.str("loop-file") == "inf";
                self.p.set("loop-file", if on { "no" } else { "inf" });
                self.say(if on { tr("Tekrar kapalı", "Repeat off") } else { tr("Bu dosya tekrarlanacak", "This file will repeat") });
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
                let dst = match Out::beside(&base, &format!("-{}", fmt_time(self.p.num("time-pos")).replace(':', ".")), "png").reserve() {
                    Ok(d) => d,
                    Err(e) => return self.oops(trf!("Kaydedilemedi: {e}", "Couldn't save: {e}")),
                };
                if let Err(e) = self.p.shot(&dst) {
                    return self.oops(trf!("Kare kaydedilemedi: {e}", "The frame couldn't be saved: {e}"));
                }
                self.toast = Some(Toast { text: trf!("Kare kaydedildi: {}", "Frame saved: {}", file_name(&dst)), until: Instant::now() + Duration::from_secs(4), bad: false, undo: false, file: Some(dst) });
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
                    Source::Alike => shell::save_dir().join(format!("{}.x", tr("Benzer fotoğraflar", "Similar photos"))),
                    Source::Time => shell::save_dir().join(format!("{}.x", tr("Zaman çizelgesi", "Timeline"))),
                    Source::List(n) | Source::Album(n) | Source::Tag(n) => shell::save_dir().join(format!("{}.x", safe_name(n))),
                    Source::None => return,
                };
                if let Some(d) = shell::save_dialog(self.hwnd, &sibling(&base, "", "m3u8"), "M3U8", "m3u8") {
                    let v: Vec<Item> = self.items.iter().filter(|i| i.kind.is_media()).cloned().collect();
                    if v.is_empty() {
                        return self.oops(tr("Listeye eklenecek video ya da müzik yok", "There are no videos or music to add to a list"));
                    }
                    match crate::playlist::write(&d, &v) {
                        Ok(()) => {
                            let _ = self.store.add_list(&d.file_stem().unwrap_or_default().to_string_lossy(), &d.to_string_lossy());
                            self.say(trf!("{} öğelik liste kaydedildi", "List of {} items saved", v.len()))
                        }
                        Err(e) => self.oops(trf!("Liste kaydedilemedi: {e}", "The list couldn't be saved: {e}")),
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
                self.dates_here();
            }
            Act::Group(g) => {
                self.home.group = g;
                self.home.dirty = true;
                self.home.by = 0.0;
                self.home.tby = 0.0;
            }
            Act::Pick(i) => self.pick(i),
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
                self.say(if n > 0 { trf!("Yayın kalitesi: {}", "Stream quality: {}", crate::player::fmt_rate(n)) } else { tr("Yayın kalitesi: otomatik", "Stream quality: automatic").into() });
            }
            Act::Feature(i) => {
                self.home.focus = (0, i);
                self.home.on_tabs = false;
            }
            Act::UpCheck => self.update_check(),
            Act::UpGet => self.update_get(),
            Act::UpStop => self.update_stop(),
            Act::UpRun => self.update_run(),
            Act::UpPage => {
                shell::exec(self.hwnd, "open", crate::guncel::PAGE);
            }
            Act::UpAuto => {
                let on = self.st.num("oto_guncel", 0.0) > 0.0;
                self.st.set("oto_guncel", !on as i32);
            }
            Act::Forget => self.forget(),
            a => self.music_act(a),
        }
    }
    pub fn apply_theme(&mut self) {
        self.sys_dark = shell::system_dark();
        self.g.contrast = shell::contrast();
        crate::ui::set_motion();
        let d = self.dark();
        self.g.set_dark(d);
        crate::dark_frame(self.hwnd, d);
    }
    /// Seçilen tema: 0 sistem, 1 açık, 2 koyu.
    pub fn dark(&self) -> bool {
        if self.g.contrast.is_some() {
            return self.g.theme.dark;
        }
        match self.st.num("tema", 0.0) as u8 {
            1 => false,
            2 => true,
            _ => self.sys_dark,
        }
    }
    /// "act Ad": ekrandaki düğmeyi eylem adıyla çalıştırır; "dok": düğmeleri ve durumu stderr'e yazar; "jobs": süren iş sayısı.
    #[cfg(feature = "arac")]
    pub fn test_command(&mut self, s: &str) -> isize {
        let (c, v) = s.split_once(' ').unwrap_or((s, ""));
        match c {
            "act" => {
                let Some(a) = self.hot.iter().rev().map(|h| h.act.clone()).find(|a| format!("{a:?}").starts_with(v)) else { return 0 };
                self.act(a);
                1
            }
            // "mon 2560 1440": pencere o boyda bir ekrana taşınmış gibi
            "mon" => {
                let m = v.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                self.set_mon(m.unwrap_or((1920, 1080)));
                1
            }
            "birak" => {
                self.dropped(v.split('|').map(PathBuf::from).collect());
                1
            }
            // Ekran kartı aygıtı kaybolmuş gibi: sıradaki çizim hata verir.
            "kayip" => {
                self.lost = true;
                1
            }
            "boy" => self.cur().map_or(0, |c| c.img.w as isize),
            "dok" => {
                let v: Vec<String> = self.hot.iter().filter(|h| !matches!(h.act, Act::Block | Act::Canvas | Act::Caption)).map(|h| format!("{:?}", h.act)).collect();
                eprintln!("dok {:?} {:?} src={:?} vis={:?} toast={:?} {}", self.screen, self.item().map(|i| i.title.clone()), self.source, self.home.vis.iter().take(40).map(|i| &*self.items[*i].title).collect::<Vec<_>>(), self.toast.as_ref().map(|t| t.text.clone()), v.join(" | "));
                1
            }
            "jobs" => self.jobs.len() as isize,
            // "kalem 0.8": sonraki çizgiler bu basınçla; "kalem 0.8 s": kalemin silgi ucu.
            "kalem" => {
                let mut q = v.split(' ');
                self.dr.pen = q.next().and_then(|p| p.parse().ok()).map(|p| (p, q.next().is_some()));
                1
            }
            "cizgi" => self.look.paint.layers.iter().map(|l| l.strokes.len()).sum::<usize>() as isize,
            "goz" => self.cells().len() as isize,
            _ => -1,
        }
    }
    /// Güncellemeden sonra yeniden açılacak öğe: Ayarlar'a gelmeden önce bakılan dosya.
    pub fn last_open(&self) -> Option<String> {
        self.item().map(|i| i.key())
    }
    /// Yarım kalacak iş varsa kapanmadan önce sorar.
    pub fn try_quit(&mut self) {
        if self.jobs.is_empty() || self.ask_close {
            self.leave();
        } else {
            self.ask_close = true;
            self.menu = None;
            self.quit_after = false;
        }
    }
    /// Pencereyi kapatır. Ayarlar yazılamıyorsa önce söyler; ikinci istekte yine de kapanır.
    fn leave(&mut self) {
        if !self.told && self.st.save().is_err() {
            self.told = true;
            return self.unsaved();
        }
        if let Some(n) = self.unkept().filter(|_| !self.sd.warned) {
            self.sd.warned = true;
            return self.oops(trf!("“{n}” düzenlemesinin kopyası kaydedilmedi; yine de çıkmak için bir daha kapatın", "The edits to “{n}” haven't been saved as a copy; close again to quit anyway"));
        }
        self.quit = true;
    }
    fn unsaved(&mut self) {
        if let Err(e) = self.st.save() {
            self.oops(trf!("Ayarlar kaydedilemedi; yine de çıkmak için bir daha kapatın. {}", "The settings couldn't be saved; close again to quit anyway. {}", crate::dosya::why(&e)));
        }
    }
    pub fn closing(&mut self) {
        if self.video {
            self.mark();
        }
        let _ = self.st.save();
    }
    fn inside_bar(&self) -> bool {
        self.hit(self.mouse).is_some_and(|h| matches!(h.act, Act::Menu(_)))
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
            Screen::Browse => {
                if let Some(Act::Pick(i) | Act::Mark(i)) = over {
                    // Seçimin dışındaki bir öğeye sağ tıklanırsa komut yalnızca onu ilgilendirir.
                    if !self.home.sels.contains(&self.items[i].path) {
                        self.home.sels.clear();
                    }
                    (self.home.sel, self.idx) = (i, i);
                    true
                } else {
                    false
                }
            }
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
        let few = v.len() <= 12 && !v.iter().any(|p| p.is_dir());
        let by = self.sort;
        let read = move || -> Vec<Item> {
            let mut m: Vec<Item> = v.iter().flat_map(|p| if p.is_dir() { list_dir(p, by) } else { vec![Item::file(&std::path::absolute(p).unwrap_or(p.clone()))] }).filter(|i| !matches!(i.kind, Kind::Unknown | Kind::Playlist)).collect();
            sort(&mut m, Sort::Name);
            m
        };
        // Her dosyanın ilk baytlarına bakılır; virüs tarayıcısı yüzünden bu, dosya başına birkaç milisaniye sürebilir.
        if few {
            return self.opened(read());
        }
        self.say(tr("Dosyalar açılıyor…", "Opening the files…"));
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Opened(read())));
    }
    fn opened(&mut self, items: Vec<Item>) {
        if items.is_empty() {
            return self.oops(tr("Bırakılan dosyalarda gösterilebilecek bir şey yok", "There's nothing to show in the dropped files"));
        }
        self.from = Screen::View;
        self.set_items(items, 0, Source::List(tr("Seçilen dosyalar", "Selected files").into()));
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
        self.live_sound();
    }
    /// Yalnız ses ayarları: ekolayzer sürüklenirken görüntüye dokunulmaz.
    pub fn live_sound(&mut self) {
        let mono = self.p.v.get("audio-params").is_some_and(|a| a.get("channel-count").int() == 1);
        for (k, v) in crate::player::sound_opts(&self.st, self.mu.karaoke && !mono) {
            self.p.set(&k, &v);
        }
        self.p.set("pitch", &format!("{:.5}", 2f64.powf(self.mu.pitch as f64 / 12.0)));
    }
    pub fn back(&mut self) {
        if self.help {
            self.help = false;
        } else if self.ask_close {
            self.ask_close = false;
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
        } else if self.cmp.is_some() && self.from != Screen::Browse {
            self.compare();
        } else if self.screen == Screen::Browse && !self.home.sels.is_empty() {
            self.home.sels.clear();
        } else if self.screen == Screen::View && self.from != Screen::View {
            self.leave_media();
            (self.cmp, self.cmp_at) = (None, 0);
            if self.alike_wait {
                return self.show_alike();
            }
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
        if self.screen == Screen::Browse {
            let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
            if !v.is_empty() && shell::copy_files(self.hwnd, &v) {
                self.say(if v.len() == 1 { tr("Dosya kopyalandı", "File copied").into() } else { trf!("{} dosya kopyalandı", "{} files copied", v.len()) });
            }
            return;
        }
        let Some(it) = self.item().cloned() else { return };
        if it.url {
            return self.tool(Tool::CopyPath);
        }
        if it.kind.is_image() {
            let edited = self.edited() || self.ev != 0.0;
            let Some(rec) = self.recipe() else { return };
            let h = self.hwnd.0 as isize;
            self.job(tr("Kopyalanıyor", "Copying"), move |_, _| {
                let p = rec()?;
                if shell::copy_media(HWND(h as *mut _), if edited { None } else { Some(&it.path) }, Some(&p)) {
                    Ok((tr("Kopyalandı", "Copied").into(), None))
                } else {
                    Err(tr("Pano meşgul, yeniden deneyin", "The clipboard is busy, try again").into())
                }
            });
        } else if shell::copy_media(self.hwnd, Some(&it.path), None) {
            self.say(tr("Dosya kopyalandı", "File copied"));
        }
    }
    // ---------------------------------------------------------------- kırpma
    fn toggle_crop(&mut self) {
        if self.video || self.cur().is_none() {
            return;
        }
        if self.crop.take().is_none() {
            self.crop_begin();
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
            c.want = r((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        }
        self.crop_settle();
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
        let Some((old, tilt)) = self.crop.as_ref().map(|c| (c.r, c.angle)) else { return };
        let mut q = r(x0, y0, x1 - x0, y1 - y0);
        if !self.crop_ok(q, tilt) {
            // Eğik görüntünün dışına taşmadan gidilebilen en uzak yer.
            let mix = |t: f32| r(old.x + (q.x - old.x) * t, old.y + (q.y - old.y) * t, old.w + (q.w - old.w) * t, old.h + (q.h - old.h) * t);
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..14 {
                let m = (lo + hi) / 2.0;
                if self.crop_ok(mix(m), tilt) { lo = m } else { hi = m }
            }
            q = mix(lo);
        }
        if let Some(c) = self.crop.as_mut() {
            (c.r, c.want) = (q, q);
        }
    }

    // ---------------------------------------------------------------- kaydırıcılar
    /// (değer 0-1, görünen metin)
    pub fn sl_get(&self, s: Sl) -> (f32, String) {
        let pct = |v: f32| if v == 0.0 { "0".into() } else { format!("{:+.0}", v * 100.0) };
        let n = |k: &str, d: f64| self.st.num(k, d) as f32;
        match s {
            Sl::Exposure => ((self.look.adj.exposure + 2.0) / 4.0, fmt_num(self.look.adj.exposure as f64, 2)),
            Sl::Contrast => ((self.look.adj.contrast + 1.0) / 2.0, pct(self.look.adj.contrast)),
            Sl::Saturation => ((self.look.adj.saturation + 1.0) / 2.0, pct(self.look.adj.saturation)),
            Sl::Temp => ((self.look.adj.temp + 1.0) / 2.0, pct(self.look.adj.temp)),
            Sl::Quality => ((self.ex_q - 0.3) / 0.7, trf!("%{:.0}", "{:.0}%", self.ex_q * 100.0)),
            Sl::HdrEv => ((self.ev + 6.0) / 12.0, format!("{} EV", fmt_num(self.ev as f64, 1))),
            Sl::Seek => {
                let d = self.p.num("duration");
                (if d > 0.0 { (self.p.num("time-pos") / d) as f32 } else { 0.0 }, String::new())
            }
            Sl::Page => (self.page as f32 / (self.pages().max(2) - 1) as f32, format!("{} / {}", self.page + 1, self.pages())),
            Sl::Volume => (self.vol / 130.0, trf!("%{:.0}", "{:.0}%", self.vol)),
            Sl::SubSize => ((n("altyazi_boyut", 1.0) - 0.4) / 2.1, trf!("%{:.0}", "{:.0}%", n("altyazi_boyut", 1.0) * 100.0)),
            Sl::SubPos => (n("altyazi_konum", 95.0) / 100.0, trf!("%{:.0}", "{:.0}%", n("altyazi_konum", 95.0))),
            Sl::SubOutline => (n("altyazi_kontur", 2.2) / 6.0, fmt_num(self.st.num("altyazi_kontur", 2.2), 1)),
            Sl::SubDelay => ((self.p.num("sub-delay") as f32 + 10.0) / 20.0, trf!("{} sn", "{} s", fmt_num(self.p.num("sub-delay"), 1))),
            Sl::AudioDelay => ((self.p.num("audio-delay") as f32 + 2.0) / 4.0, trf!("{} sn", "{} s", fmt_num(self.p.num("audio-delay"), 2))),
            Sl::VBright | Sl::VContrast | Sl::VSat | Sl::VGamma => {
                let v = n(vkey(s).0, 0.0);
                ((v + 100.0) / 200.0, format!("{v:+.0}"))
            }
            Sl::Eq(i) => ((n(crate::muzik::EQ[i as usize], 0.0) + 12.0) / 24.0, String::new()),
            Sl::Balance => {
                let v = n("denge", 0.0);
                ((v + 1.0) / 2.0, if v == 0.0 { tr("Orta", "Center").into() } else { format!("{} %{:.0}", if v < 0.0 { tr("Sol", "Left") } else { tr("Sağ", "Right") }, v.abs() * 100.0) })
            }
            Sl::Pitch => ((self.mu.pitch + 12.0) / 24.0, if self.mu.pitch == 0.0 { tr("Özgün", "Original").into() } else { trf!("{:+.0} yarım ses", "{:+.0} semitones", self.mu.pitch) }),
            Sl::DrawSize | Sl::DrawFlow | Sl::DrawCalm | Sl::DrawInk(_) | Sl::LayerFlow => self.draw_get(s),
            _ => self.ed_get(s),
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
            Sl::DrawSize | Sl::DrawFlow | Sl::DrawCalm | Sl::DrawInk(_) | Sl::LayerFlow => App::draw_default(s),
            _ => App::ed_default(s),
        }
    }
    pub fn slide(&mut self, s: Sl, t: f32, last: bool) {
        let t = t.clamp(0.0, 1.0);
        // Ortadaki sıfıra yapışma
        let mid = |t: f32| if (t - 0.5).abs() < 0.018 { 0.0 } else { t * 2.0 - 1.0 };
        if App::is_look(s) {
            self.snap(hash(&(s, self.sd.ch)));
        }
        match s {
            Sl::Exposure => self.look.adj.exposure = mid(t) * 2.0,
            Sl::Contrast => self.look.adj.contrast = mid(t),
            Sl::Saturation => self.look.adj.saturation = mid(t),
            Sl::Temp => self.look.adj.temp = mid(t),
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
            Sl::Eq(i) => {
                self.st.set(crate::muzik::EQ[i as usize], (mid(t) * 12.0).round());
                self.st.set("eq", 1);
            }
            Sl::Balance => self.st.set("denge", format!("{:.2}", mid(t))),
            Sl::Pitch => self.mu.pitch = (mid(t) * 12.0).round(),
            Sl::DrawSize | Sl::DrawFlow | Sl::DrawCalm | Sl::DrawInk(_) | Sl::LayerFlow => self.draw_slide(s, t),
            _ => self.ed_slide(s, t),
        }
        // Süzgeç zinciri her piksel hareketinde yeniden kurulmaz.
        if matches!(s, Sl::Eq(_) | Sl::Balance | Sl::Pitch) && (last || self.mu.tuned.is_none_or(|t| t.elapsed().as_millis() > 150)) {
            self.mu.tuned = Some(Instant::now());
            self.live_sound();
        }
        if matches!(s, Sl::SubSize | Sl::SubPos | Sl::SubOutline) {
            self.live_opts();
        }
    }
    pub fn volume(&mut self, d: f32) {
        let v = (self.vol + d).clamp(0.0, 130.0);
        self.slide(Sl::Volume, v / 130.0, true);
        self.say(trf!("Ses %{:.0}", "Volume {:.0}%", self.vol));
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
            Drag::Slide(s, a) => self.slide(s, self.slide_at(s, a, x, y), false),
            Drag::Crop { edge, at, r0 } => self.crop_drag(edge, at, r0),
            Drag::Mark(w, at) => self.ed_drag(w, at),
            Drag::Draw => self.draw_drag(false),
            Drag::None => {}
        }
    }
    /// Kaydırıcıdaki yer (0–1); ekolayzer bantları dikeydir.
    fn slide_at(&self, s: Sl, a: R, x: f32, y: f32) -> f32 {
        match s {
            Sl::Eq(_) => 1.0 - (y - self.mu.eq_y.0) / self.mu.eq_y.1.max(1.0),
            Sl::Curve(_) => 1.0 - (y - self.sd.curve_y.0) / self.sd.curve_y.1.max(1.0),
            _ => (x - a.x) / a.w,
        }
    }
    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.kf = None;
        self.mouse_move(x, y);
        let Some((act, a)) = self.hit((x, y)).map(|h| (h.act.clone(), h.r)) else { return };
        if !matches!(act, Act::TagField(_)) {
            self.mu.focus = None;
        }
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
                self.slide(*s, self.slide_at(*s, track, x, y), false);
            }
            Act::Canvas => {
                if self.cmp.is_some() {
                    self.cmp_at = self.cell_at(x, y);
                }
                if !self.picking && self.draw_down(x, y) {
                    (self.drag, self.press) = (Drag::Draw, Some(act));
                    return;
                }
                if let Some(d) = if self.picking { None } else { self.ed_down(x, y) } {
                    (self.drag, self.press) = (d, Some(act));
                    return;
                }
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
            return self.slide(s, self.slide_at(s, a, x, y), true);
        }
        if d == Drag::Draw {
            return self.draw_up();
        }
        if let Drag::Mark(w, at) = d {
            return self.ed_drop(w, at);
        }
        if p == Act::Canvas {
            if let Drag::Pan { moved: false, .. } = d {
                if self.picking {
                    if let Some((_, c)) = self.pixel() {
                        let hex = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
                        if shell::copy_text(self.hwnd, &hex) {
                            self.say(trf!("{hex} kopyalandı", "{hex} copied"));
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
        // Art arda gelen kısa çizgiler Windows'a çift tıklama gibi görünür.
        if self.drawing() && self.hit((x, y)).is_some_and(|h| h.act == Act::Canvas) {
            return self.mouse_down(x, y);
        }
        if self.ed_double(x, y) {
            return;
        }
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
        if !horiz && self.music_wheel(d) {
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
        let p = match self.shown_look() {
            Some(s) => &*s.pix,
            None => self.anim.as_ref().and_then(|a| a.frames.get(a.cur)).map(|f| &f.0).unwrap_or(&c.pix),
        };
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
        } else if self.tag_char(c) {
            // etiket alanına yazıldı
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
        self.mods = (ctrl, shift);
        if self.focus_key(vk, ctrl, shift) {
            return;
        }
        let paste = ctrl && vk == b'V' as u16;
        // Metin alanı açıksa önce o alır.
        let hwnd = self.hwnd;
        if self.ask_close {
            return match vk {
                0x0D => self.act(Act::CloseHow(1)),
                0x1B => self.ask_close = false,
                _ => {}
            };
        }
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
        if self.tag_key(vk, ctrl, shift) {
            return;
        }
        if self.menu.is_none() && !self.help && !ctrl && (self.draw_key(vk) || self.ed_key(vk, shift)) {
            return;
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
                b'T' => Act::Pin,
                b'Z' if shift => Act::Ed(Ed::Redo),
                b'Z' if self.undo_look() => Act::Ed(Ed::Undo),
                b'Z' => Act::Undo,
                b'Y' if self.screen == Screen::View && img => Act::Ed(Ed::Redo),
                b'A' if self.screen == Screen::Browse => Act::SelectAll,
                b'B' if self.screen != Screen::Home => Act::Menu(Menu::Album),
                b'G' if self.screen != Screen::Home && !(self.screen == Screen::View && self.doc()) => Act::Al(Al::Tags),
                0x20 if self.screen == Screen::Browse => Act::Mark(self.home.sel),
                b'0'..=b'5' if self.screen != Screen::Home => Act::Stars(vk as u8 - b'0'),
                0x60..=0x65 if self.screen != Screen::Home => Act::Stars(vk as u8 - 0x60),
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
        if self.screen != Screen::Home {
            let send = |s: &mut Self, m| if s.targets().is_empty() { Act::Block } else { Act::Menu(m) };
            let a = match vk {
                0x71 => Act::Rename,
                0x76 => send(self, Menu::MoveTo),
                0x77 => send(self, Menu::CopyTo),
                0x4B if self.screen == Screen::Browse && self.home.sels.len() >= 2 || self.screen == Screen::View && img => Act::Compare,
                0x09 if self.cmp.is_some() => {
                    self.cmp_at = (self.cmp_at + 1) % self.cells().len();
                    return;
                }
                _ => Act::Block,
            };
            if a != Act::Block {
                self.mods = (false, false);
                return self.act(a);
            }
        }
        if self.screen != Screen::View {
            return self.home_key(vk);
        }
        if self.crop.is_some() {
            if vk == 0x0D {
                self.act(Act::Ed(Ed::CropOk));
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
        if self.music() {
            let a = match vk {
                0x45 => Act::Panel(Tab::Sound),
                0x44 => Act::Panel(Tab::Tags),
                0x53 => Act::Side(1),
                0x51 => Act::Side(2),
                0x4B => Act::Shuffle,
                // Görüntüye özel tuşlar müzikte bir şey yapmaz.
                0x52 | 0x50 | 0x5A | 0x58 | 0xBC | 0xBE => return,
                _ => Act::Block,
            };
            if a != Act::Block {
                return self.act(a);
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
                b'M' => Act::Panel(Tab::Mark),
                b'D' if img => Act::Panel(Tab::Draw),
                b'S' if !img => Act::Panel(Tab::Subs),
                b'P' if !img => Act::Shot,
                b'L' if !img => Act::Loop,
                b'A' if !img => Act::AbSet(0),
                b'B' if !img => Act::AbSet(1),
                b'Z' | b'X' if !img => {
                    let d = self.p.num("sub-delay") + if vk as u8 == b'Z' { -0.1 } else { 0.1 };
                    self.p.set("sub-delay", &format!("{d:.1}"));
                    return self.say(trf!("Altyazı gecikmesi: {} sn", "Subtitle delay: {} s", fmt_num(d, 1)));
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
pub fn copy_pix(p: &Pix) -> Pix {
    Pix { w: p.w, h: p.h, data: p.data.clone(), opaque: p.opaque }
}
/// Başka kullanan yoksa görüntüyü kopyalamadan alır.
pub fn own_pix(p: Arc<Pix>) -> Pix {
    Arc::try_unwrap(p).unwrap_or_else(|a| copy_pix(&a))
}
pub fn vkey(s: Sl) -> (&'static str, &'static str) {
    match s {
        Sl::VBright => ("v_parlaklik", "brightness"),
        Sl::VContrast => ("v_kontrast", "contrast"),
        Sl::VSat => ("v_doygunluk", "saturation"),
        _ => ("v_gama", "gamma"),
    }
}
pub fn sibling_dir(p: &Path, suffix: &str) -> Result<PathBuf, String> {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = p.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut d = base.join(format!("{stem}{suffix}"));
    let mut n = 2;
    // Klasörü açan iş onun sahibidir: aynı anda başlayan ikinci iş sıradaki adı alır.
    loop {
        match std::fs::create_dir(&d) {
            Ok(()) => return Ok(d),
            Err(e) if crate::guvenli::taken(&e) => d = base.join(format!("{stem}{suffix} {n}")),
            Err(e) => return Err(trf!("Klasör oluşturulamadı: {e}", "The folder couldn't be created: {e}")),
        }
        n += 1;
    }
}
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { tr("yayın", "stream").into() } else { t }
}
