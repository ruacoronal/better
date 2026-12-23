//! Fotoğraf düzenleme bölümü: geri alma, canlı ön izleme, işaretler, hazır ayarlar ve filigran.
//! Piksel işlemleri `duzelt.rs`te, işaret çizimi `isaret.rs`tedir.
use crate::app::*;
use crate::decode::Pix;
use crate::dil::tr;
use crate::duzelt::{self, Geo, Look, Spot, FLAT};
use crate::export::Adjust;
use crate::gfx::*;
use crate::icons;
use crate::isaret::{color_name, Mark, Place, Shape, Water, COLORS};
use crate::loader::*;
use crate::trf;
use crate::ui::{b, bo, Btn};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Ed {
    Undo,
    Redo,
    CropOk,
    /// İşaret aracı.
    Shape(Shape),
    /// Seçili türden bir işareti ortaya koyar (klavye için).
    Add,
    Sel(usize),
    Del,
    Color(u8),
    Text,
    /// Rötuş aracı: `true` kırmızı göz, `false` leke.
    Spot(bool),
    Auto,
    Grey,
    Curve(u8),
    CurveFlat,
    Preset(usize),
    PresetSave,
    PresetDrop,
    /// Toplu dönüştürmede kullanılacak hazır ayar; `usize::MAX` yok.
    ForBatch(usize),
    Water,
    WaterText,
    WaterAt(u8),
    WaterColor(u8),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brush {
    None,
    Mark(Shape),
    Spot(bool),
    Grey,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pull {
    /// Yeni işaretin ikinci ucu.
    New(usize),
    Move(usize),
    /// Seçili işaretin ucu: `true` ikinci uç.
    End(usize, bool),
}
type Snap = (Look, u8, bool, bool);
/// Kopyası kaydedilen hâl.
pub struct Kept(CKey, Snap);
#[derive(Default)]
struct Past {
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// Kopyası en son kaydedilen hâl.
    kept: Option<Snap>,
}
#[derive(Clone, PartialEq)]
pub struct Key {
    ck: CKey,
    px: (u32, u32),
    frame: usize,
    ev: f32,
    pub look: Look,
}
pub struct Shown {
    pub key: Key,
    pub img: Img,
    pub pix: Arc<Pix>,
    pub hist: Box<[[f32; 256]; 3]>,
}
/// Arka planda hazırlanan ön izleme.
pub struct Fresh {
    key: Key,
    out: Result<(Tex, Arc<Pix>, Box<[[f32; 256]; 3]>), String>,
}
pub struct Studio {
    /// Canlı düzenlemenin ait olduğu görüntü.
    at: Option<CKey>,
    past: Past,
    memo: HashMap<CKey, (Snap, Past)>,
    /// Son değiştirilen ayar: art arda gelen adımlar tek geri alma sayılır.
    tag: (u64, Instant),
    /// Son düzenlemede dosya işlemi yığınının boyu (Ctrl+Z sırası için).
    files: usize,
    view: Option<Shown>,
    busy: bool,
    failed: Option<Key>,
    pub brush: Brush,
    pub sel: Option<usize>,
    pub color: u8,
    pub size: f32,
    pub spot: f32,
    pub ch: u8,
    /// Eğri alanının dikey yeri.
    pub curve_y: (f32, f32),
    pub presets: Presets,
    pub for_batch: Option<(String, Look)>,
    text_at: Option<(f32, f32)>,
    from: ((f32, f32), (f32, f32)),
    pub warned: bool,
}
impl Studio {
    pub fn new(dir: &Path) -> Studio {
        Studio { at: None, past: Past::default(), memo: HashMap::new(), tag: (0, Instant::now()), files: 0, view: None, busy: false, failed: None, brush: Brush::None, sel: None, color: 0, size: 0.35, spot: 0.35, ch: 0, curve_y: (0.0, 1.0), presets: Presets::load(dir), for_batch: None, text_at: None, from: Default::default(), warned: false }
    }
    pub fn can_undo(&self) -> bool {
        !self.past.undo.is_empty()
    }
}

// ---------------------------------------------------------------- hazır ayarlar

/// `hazir.tsv`: ad, ayar metni. Tanınmayan satırlar (yeni sürümden gelenler) olduğu gibi korunur.
pub struct Presets {
    file: PathBuf,
    pub v: Vec<(String, Look)>,
}
type Lines = (Vec<(String, Look)>, Vec<String>);
impl Presets {
    pub fn load(dir: &Path) -> Presets {
        let file = dir.join("hazir.tsv");
        Presets { v: Self::read(&file).map(|r| r.0).unwrap_or_default(), file }
    }
    fn read(f: &Path) -> std::io::Result<Lines> {
        let (mut v, mut rest) = (vec![], vec![]);
        for l in crate::guvenli::read_text(f)?.lines().filter(|l| !l.trim().is_empty()) {
            match l.split_once('\t').and_then(|(n, t)| Some((n.to_string(), Look::from_text(t)?))) {
                Some(p) => v.push(p),
                None => rest.push(l.to_string()),
            }
        }
        Ok((v, rest))
    }
    /// Dosya okunamıyorsa hiçbir şey yazılmaz: eski ayarların üstüne boş liste gelmez.
    pub fn edit(&mut self, f: impl FnOnce(&mut Vec<(String, Look)>)) -> std::io::Result<()> {
        crate::guvenli::locked("hazir", || {
            let (mut v, rest) = Self::read(&self.file)?;
            f(&mut v);
            let s: String = v.iter().map(|(n, l)| format!("{n}\t{}\n", l.to_text())).chain(rest.iter().map(|l| format!("{l}\n"))).collect();
            let _ = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")));
            crate::util::write_atomic(&self.file, s.as_bytes())?;
            self.v = v;
            Ok(())
        })
    }
}
pub fn built_in() -> Vec<(String, Look)> {
    let a = Adjust::default();
    let l = |adj| Look { adj, ..Look::default() };
    vec![
        (tr("Canlı", "Vivid").into(), l(Adjust { contrast: 0.12, saturation: 0.28, shadows: 0.15, sharp: 0.2, ..a })),
        (tr("Sıcak", "Warm").into(), l(Adjust { temp: 0.35, saturation: 0.06, shadows: 0.1, ..a })),
        (tr("Siyah beyaz", "Black and white").into(), l(Adjust { saturation: -1.0, contrast: 0.15, ..a })),
        (tr("Karanlığı aç", "Lift shadows").into(), l(Adjust { shadows: 0.7, noise: 0.25, ..a })),
    ]
}
/// Görüntüyü düzeltir, çevirir ve işaretler: ekrandakiyle aynı sonuç, tam çözünürlükte.
pub fn finish(p: Pix, l: &Look, turn: (u8, bool, bool)) -> Result<Pix, String> {
    let nat = (p.w as f32, p.h as f32);
    let p = duzelt::render(p, l)?;
    let mut p = crate::export::transform(p, turn.0, turn.1, turn.2)?;
    crate::isaret::stamp(&mut p, l, nat, turn)?;
    Ok(p)
}

impl App {
    pub fn facing(&self) -> (u8, bool, bool) {
        (self.v.rot, self.v.fh, self.v.fv)
    }
    fn state(&self) -> Snap {
        (self.look.clone(), self.v.rot, self.v.fh, self.v.fv)
    }
    fn put_state(&mut self, s: Snap) {
        let turned = (s.1, s.2, s.3) != self.facing() || s.0.geo != self.look.geo;
        (self.look, self.v.rot, self.v.fh, self.v.fv) = s;
        self.sd.sel = self.sd.sel.filter(|i| *i < self.look.marks.len());
        if turned {
            self.v.fit = true;
            self.v.snap_if_fit();
        }
    }
    /// Herhangi bir düzenleme var mı?
    pub fn edited(&self) -> bool {
        !self.look.is_zero() || self.facing() != (0, false, false)
    }
    // ------------------------------------------------------------ fotoğraflar arasında
    /// Fotoğraftan ayrılırken düzenleme oturum boyunca saklanır; geri dönünce sürer.
    pub fn stash(&mut self) {
        let past = std::mem::take(&mut self.sd.past);
        if let Some(k) = self.sd.at.take() {
            if self.edited() || !past.undo.is_empty() {
                let s = self.state();
                self.sd.memo.insert(k, (s, past));
            } else {
                self.sd.memo.remove(&k);
            }
        }
        self.look = Look::default();
        self.dr.forget();
        (self.v.rot, self.v.fh, self.v.fv) = (0, false, false);
        (self.sd.view, self.sd.failed, self.sd.sel) = (None, None, None);
        self.sd.tag.0 = 0;
    }
    pub fn unstash(&mut self) {
        self.sd.at = if self.video { None } else { self.ckey() };
        if let Some((s, p)) = self.sd.at.as_ref().and_then(|k| self.sd.memo.remove(k)) {
            self.sd.past = p;
            self.put_state(s);
            self.v.snap_if_fit();
        }
    }
    /// Aynı dosyanın başka sayfasına ya da sürümüne geçer. `all` ise düzenleme olduğu gibi kalır,
    /// değilse yalnız ışık, renk ve yön taşınır; işaret, rötuş ve kırpma sayfaya özeldir.
    pub fn turn_to(&mut self, all: bool, set: impl FnOnce(&mut Self)) {
        if all {
            set(self);
            (self.sd.at, self.sd.view) = (self.ckey(), None);
            return;
        }
        let (adj, curves, turn) = (self.look.adj, self.look.curves, self.facing());
        self.stash();
        set(self);
        self.unstash();
        (self.look.adj, self.look.curves) = (adj, curves);
        (self.v.rot, self.v.fh, self.v.fv) = turn;
    }
    /// Düzenlemeyi bırakır (yön dosyaya yazıldıktan sonra).
    pub fn forget_look(&mut self) {
        self.sd.past = Past::default();
        self.look = Look::default();
        (self.v.rot, self.v.fh, self.v.fv) = (0, false, false);
    }
    /// Adı değişen dosyaların düzenlemesi yeni ada geçer.
    pub fn rekey_looks(&mut self, a: &Path, b: &Path) {
        let v: Vec<CKey> = self.sd.memo.keys().filter(|k| k.path == a).cloned().collect();
        for k in v {
            let e = self.sd.memo.remove(&k).unwrap();
            self.sd.memo.insert(CKey { path: b.into(), ..k }, e);
        }
        if let Some(k) = self.sd.at.as_mut().filter(|k| k.path == a) {
            k.path = b.into();
        }
        self.sd.view = None;
    }
    pub fn kept_key(&self) -> Option<Kept> {
        let mut s = self.state();
        if let Some(g) = self.crop_geo() {
            s.0.geo = g;
        }
        Some(Kept(self.ckey()?, s))
    }
    pub fn kept(&mut self, Kept(k, s): Kept) {
        if self.sd.at.as_ref() == Some(&k) {
            self.sd.past.kept = Some(s);
        } else if let Some(m) = self.sd.memo.get_mut(&k) {
            m.1.kept = Some(s);
        }
    }
    /// Dosyanın düzenlenmiş sayfaları. Bütün sayfaları basan ve kaydeden işler özgün sayfa yerine bunları kullanır.
    /// Belgede okumak için yapılan ışık ayarı katılmaz.
    pub fn page_looks(&self) -> HashMap<u32, Look> {
        let (Some(i), Some(now)) = (self.item(), self.kept_key()) else { return HashMap::new() };
        let doc = self.doc();
        // En uygun sayfa Better'a bırakıldıysa hangisinin açıldığına bakılır.
        let at = |k: &CKey| if k.page == u32::MAX { self.cache.get(k).and_then(|e| e.best()).map_or(0, |r| r.info.page) } else { k.page };
        let old = self.sd.memo.iter().filter(|(k, _)| k.path == i.path && k.layer.is_none()).map(|(k, m)| (at(k), &m.0.0));
        old.chain([(at(&now.0), &now.1.0)])
            .map(|(n, l)| (n, if doc { Look { adj: Default::default(), curves: [FLAT; 4], ..l.clone() } } else { l.clone() }))
            .filter(|(_, l)| !l.is_zero())
            .collect()
    }
    /// Kopyası kaydedilmemiş düzenlemesi olan bir fotoğrafın adı. Yalnız yön değişikliği sayılmaz.
    pub fn unkept(&self) -> Option<String> {
        let lost = |k: &CKey, s: &Snap, p: &Past| {
            let paged = crate::formats::kind_at(&k.path).paged();
            // Belgede okumak için yapılan ışık ayarı kaybolacak bir emek değildir.
            let work = if paged { !s.0.marks.is_empty() || s.0.paint.any() || !s.0.spots.is_empty() || s.0.geo != Geo::default() } else { !s.0.is_zero() };
            let same = |q: &Snap| q == s || s.0.geo == Geo::default() && Look { geo: Geo::default(), ..q.0.clone() } == s.0;
            work && !p.kept.as_ref().is_some_and(same) && k.path.exists()
        };
        let live = self.sd.at.as_ref().filter(|k| lost(k, &self.state(), &self.sd.past));
        live.or_else(|| self.sd.memo.iter().find(|(k, m)| lost(k, &m.0, &m.1)).map(|m| m.0)).map(|k| crate::util::file_name(&k.path))
    }

    // ------------------------------------------------------------ geri alma
    /// Değişiklikten hemen önce çağrılır. Aynı ayarın art arda adımları birleşir.
    pub fn snap(&mut self, tag: u64) {
        let same = tag != 0 && self.sd.tag.0 == tag && self.sd.tag.1.elapsed() < Duration::from_millis(1500);
        self.sd.tag = (tag, Instant::now());
        self.sd.files = self.undos.len();
        self.sd.warned = false;
        if same {
            return;
        }
        let s = self.state();
        if self.sd.past.undo.last() != Some(&s) {
            self.sd.past.undo.push(s);
        }
        if self.sd.past.undo.len() > 200 {
            self.sd.past.undo.remove(0);
        }
        self.sd.past.redo.clear();
    }
    /// Ctrl+Z düzenlemeye mi, sonradan yapılan dosya işlemine mi ait?
    pub fn undo_look(&self) -> bool {
        self.screen == Screen::View && !self.video && self.sd.can_undo() && self.undos.len() <= self.sd.files
    }
    fn history(&mut self, back: bool) {
        let now = self.state();
        let p = &mut self.sd.past;
        let (from, to) = if back { (&mut p.undo, &mut p.redo) } else { (&mut p.redo, &mut p.undo) };
        // Hiçbir şey değiştirmeyen adımlar atlanır.
        let s = loop {
            match from.pop() {
                Some(s) if s == now => continue,
                s => break s,
            }
        };
        let Some(s) = s else { return self.say(if back { tr("Geri alınacak düzenleme yok", "There are no edits to undo") } else { tr("Yinelenecek düzenleme yok", "There are no edits to redo") }) };
        to.push(now);
        self.sd.tag.0 = 0;
        self.sd.files = self.undos.len();
        self.crop = None;
        self.put_state(s);
    }

    // ------------------------------------------------------------ ön izleme
    fn frame_no(&self) -> usize {
        self.anim.as_ref().map_or(0, |a| a.cur)
    }
    /// Ekranda görünmesi gereken hâl: kırpma açıkken bütün görüntü görünür.
    fn wanted(&self) -> Option<Key> {
        if self.look.is_zero() {
            return None;
        }
        let c = self.cur()?;
        let mut look = Look { water: None, paint: Default::default(), marks: self.look.marks.iter().filter(|m| m.shape.hides()).cloned().collect(), ..self.look.clone() };
        if self.crop.is_some() {
            look.geo = Geo::default();
        }
        // Yalnız renk matrisi varsa çizimi ekran kartı yapar; histogram açıkken yine de hesaplanır.
        if look.simple() && (look.adj.is_zero() || self.panel != Some(Tab::Edit)) {
            return None;
        }
        Some(Key { ck: self.ckey()?, px: (c.pix.w, c.pix.h), frame: self.frame_no(), ev: self.ev, look })
    }
    pub fn shown_look(&self) -> Option<&Shown> {
        let s = self.sd.view.as_ref()?;
        let w = self.wanted()?;
        let ok = s.key.ck == w.ck && s.key.frame == w.frame && s.key.look.geo == w.look.geo && !w.look.simple();
        ok.then_some(s)
    }
    pub fn live_hist(&self) -> Option<&[[f32; 256]; 3]> {
        match (&self.sd.view, self.wanted()) {
            (Some(s), Some(w)) if s.key.ck == w.ck => Some(&s.hist),
            _ => self.cur().map(|c| &*c.hist),
        }
    }
    /// Gerekiyorsa yeni ön izlemeyi arka planda hazırlatır; aynı anda tek iş sürer, en son hâl kazanır.
    pub fn look_update(&mut self) {
        let Some(k) = self.wanted() else {
            self.sd.view = None;
            return;
        };
        if self.sd.busy || self.sd.view.as_ref().is_some_and(|v| v.key == k) || self.sd.failed.as_ref() == Some(&k) {
            return;
        }
        // Oynayan animasyon düzenlenirken bulunduğu karede durur.
        if let Some(a) = self.anim.as_mut() {
            a.on = false;
        }
        let Some(base) = self.base_pix() else { return };
        self.sd.busy = true;
        let tx = self.tx.clone();
        self.pool.push(300, 0, move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let p = Arc::new(duzelt::render(copy_pix(&base), &k.look)?);
                Ok((upload(&p)?, p.clone(), crate::decode::histogram(&p)))
            }));
            tx.send(Msg::Look(Box::new(Fresh { key: k, out: r.unwrap_or_else(|_| Err(tr("Ön izleme hazırlanamadı", "The preview couldn't be prepared").into())) })));
        });
    }
    pub fn on_look(&mut self, f: Fresh) {
        self.sd.busy = false;
        if self.ckey().as_ref() != Some(&f.key.ck) {
            return;
        }
        match f.out {
            Ok((t, pix, hist)) => {
                if let Some(img) = self.g.img(&t) {
                    let turned = self.sd.view.as_ref().map(|v| v.key.look.geo) != Some(f.key.look.geo);
                    self.sd.view = Some(Shown { key: f.key, img, pix, hist });
                    if turned {
                        self.v.snap_if_fit();
                    }
                }
            }
            Err(e) => {
                self.sd.failed = Some(f.key);
                self.oops(e);
            }
        }
    }

    // ------------------------------------------------------------ yerler
    /// Ekrandaki görüntünün ufuk ve kırpması.
    fn geo_now(&self) -> Geo {
        match &self.crop {
            Some(c) => Geo { angle: c.angle, ..Geo::default() },
            None => self.shown_look().map_or(Geo::default(), |s| s.key.look.geo),
        }
    }
    pub fn whole(&self) -> Option<(f32, f32)> {
        self.cur().map(|c| (c.info.nat.0 as f32, c.info.nat.1 as f32))
    }
    /// Görünen (kırpılmış) görüntünün döndürülmemiş ölçüsü.
    pub fn nat(&self) -> Option<(f32, f32)> {
        let (n, g) = (self.whole()?, self.geo_now());
        Some(((n.0 * g.crop[2]).max(1.0), (n.1 * g.crop[3]).max(1.0)))
    }
    /// Kırpma ekranında ufuk açısı (ekrandaki yöne göre derece).
    pub fn tilt(&self) -> f32 {
        self.crop.as_ref().map_or(0.0, |c| if self.v.fh != self.v.fv { -c.angle } else { c.angle })
    }
    /// Fotoğraftaki orandan ekran noktasına çeviren işlev ve çizim birimi.
    pub fn placing(&self) -> Option<(impl Fn((f32, f32)) -> (f32, f32), f32)> {
        let (d, n, g, t) = (self.dims()?, self.whole()?, self.geo_now(), self.facing());
        let (a, k, c) = (self.area(), self.v.z / self.g.scale, self.v.c);
        let f = move |p: (f32, f32)| {
            let v = duzelt::to_view(&g, n, t, p);
            (a.cx() + (v.0 * d.0 - c.0) * k, a.cy() + (v.1 * d.1 - c.1) * k)
        };
        Some((f, k * n.0.max(n.1) / 1000.0))
    }
    /// Ekran noktasının fotoğraftaki oranı.
    pub fn to_photo(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (d, i) = (self.dims()?, self.to_image(x, y));
        Some(duzelt::from_view(&self.geo_now(), self.whole()?, self.facing(), (i.0 / d.0, i.1 / d.1)))
    }
    pub fn paint_marks_over(&self) {
        let Some((map, unit)) = self.placing() else { return };
        let (k, rt) = (self.g.kit(), &*self.g.ctx as &ID2D1RenderTarget);
        let _ = k.draw(rt, &self.look.marks, &Place { map: &map, unit });
        // Kırpma açıkken filigranın yeri henüz belli değildir.
        if let (Some(w), None) = (&self.look.water, &self.crop) {
            if let Some(d) = self.dims() {
                let ((x0, y0), z) = (self.to_screen(0.0, 0.0), self.v.z / self.g.scale);
                let _ = k.water(rt, w, r(x0, y0, d.0 * z, d.1 * z));
            }
        }
    }

    // ------------------------------------------------------------ kırpma
    /// Kırpma çerçevesinin fotoğraftaki karşılığı.
    pub fn crop_geo(&self) -> Option<Geo> {
        let (c, d) = (self.crop.as_ref()?, self.dims()?);
        Some(self.geo_of(c.r, c.angle, d))
    }
    fn geo_of(&self, q: R, angle: f32, d: (f32, f32)) -> Geo {
        let a = duzelt::unturn(self.facing(), (q.x / d.0, q.y / d.1));
        let b = duzelt::unturn(self.facing(), (q.right() / d.0, q.bottom() / d.1));
        Geo { angle, crop: [a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()] }
    }
    pub fn crop_ok(&self, q: R, angle: f32) -> bool {
        let (Some(d), Some(n)) = (self.dims(), self.whole()) else { return true };
        angle == 0.0 || duzelt::fits(&self.geo_of(q, angle, d), n)
    }
    fn rect_of(&self, g: &Geo, d: (f32, f32)) -> R {
        let n = self.whole().unwrap_or(d);
        let f = |x, y| duzelt::to_view(&Geo::default(), n, self.facing(), (x, y));
        let (a, b) = (f(g.crop[0], g.crop[1]), f(g.crop[0] + g.crop[2], g.crop[1] + g.crop[3]));
        r(a.0.min(b.0) * d.0, a.1.min(b.1) * d.1, (a.0 - b.0).abs() * d.0, (a.1 - b.1).abs() * d.1)
    }
    /// Kullanıcının çizdiği çerçeve (`want`) açıya sığacak kadar küçültülür; açı geri gelince büyür.
    pub fn crop_settle(&mut self) {
        let (Some(c), Some(d), Some(n)) = (&self.crop, self.dims(), self.whole()) else { return };
        let g = duzelt::fit_inside(&self.geo_of(c.want, c.angle, d), n);
        let q = self.rect_of(&g, d);
        if let Some(c) = self.crop.as_mut() {
            c.r = q;
        }
    }
    pub fn crop_begin(&mut self) {
        let g = self.look.geo;
        // Ölçüler kırpılmamış görüntüye göre hesaplanmalı.
        self.crop = Some(Crop { r: r(0.0, 0.0, 1.0, 1.0), want: r(0.0, 0.0, 1.0, 1.0), ratio: 0, angle: g.angle });
        let Some((w, h)) = self.dims() else {
            self.crop = None;
            return;
        };
        let q = if g == Geo::default() { r(w * 0.08, h * 0.08, w * 0.84, h * 0.84) } else { self.rect_of(&g, (w, h)) };
        if let Some(c) = self.crop.as_mut() {
            (c.r, c.want) = (q, q);
        }
        (self.sd.brush, self.sd.sel) = (Brush::None, None);
    }
    pub fn crop_apply(&mut self) {
        let Some(g) = self.crop_geo() else { return };
        self.snap(0);
        let all = g.angle.abs() < 0.01 && g.crop[0] < 0.001 && g.crop[1] < 0.001 && g.crop[2] > 0.998 && g.crop[3] > 0.998;
        self.look.geo = if all { Geo::default() } else { g };
        self.crop = None;
        self.v.fit = true;
        self.v.snap_if_fit();
    }

    // ------------------------------------------------------------ kaydırıcılar
    fn sel_mark(&mut self) -> Option<&mut Mark> {
        let i = self.sd.sel?;
        self.look.marks.get_mut(i)
    }
    /// Bir düzenleme kaydırıcısı mı? Öyleyse değişmeden önce geri alma adımı oluşur.
    pub fn is_look(s: Sl) -> bool {
        matches!(s, Sl::Exposure | Sl::Contrast | Sl::Saturation | Sl::Temp | Sl::Tint | Sl::Shadows | Sl::Lights | Sl::Sharp | Sl::Noise | Sl::Curve(_) | Sl::WaterSize | Sl::WaterAlpha | Sl::LayerFlow)
    }
    pub fn ed_get(&self, s: Sl) -> (f32, String) {
        let a = &self.look.adj;
        let pct = |v: f32| trf!("%{:.0}", "{:.0}%", v * 100.0);
        let both = |v: f32| ((v + 1.0) / 2.0, if v == 0.0 { "0".into() } else { format!("{:+.0}", v * 100.0) });
        match s {
            Sl::Tint => both(a.tint),
            Sl::Shadows => both(a.shadows),
            Sl::Lights => both(a.lights),
            Sl::Sharp => (a.sharp, pct(a.sharp)),
            Sl::Noise => (a.noise, pct(a.noise)),
            Sl::Angle => ((self.tilt() + 30.0) / 60.0, format!("{}°", crate::util::fmt_num(self.tilt() as f64, 1))),
            Sl::Curve(i) => {
                let v = self.look.curves[self.sd.ch as usize & 3][i as usize % 5];
                (v, format!("{:.0}", v * 255.0))
            }
            Sl::MarkSize => {
                let v = self.sd.sel.and_then(|i| self.look.marks.get(i)).map_or(self.sd.size, |m| m.size);
                (v, pct(v))
            }
            Sl::SpotSize => (self.sd.spot, pct(self.sd.spot)),
            Sl::WaterSize => self.look.water.as_ref().map_or((0.0, String::new()), |w| (w.size, pct(w.size))),
            Sl::WaterAlpha => self.look.water.as_ref().map_or((0.0, String::new()), |w| (w.alpha, pct(w.alpha))),
            _ => (0.0, String::new()),
        }
    }
    pub fn ed_default(s: Sl) -> f32 {
        match s {
            Sl::Sharp | Sl::Noise => 0.0,
            Sl::Curve(i) => FLAT[i as usize % 5],
            Sl::MarkSize | Sl::SpotSize => 0.35,
            Sl::WaterSize => 0.25,
            Sl::WaterAlpha => 0.6,
            _ => 0.5,
        }
    }
    pub fn ed_slide(&mut self, s: Sl, t: f32) {
        let mid = |t: f32| if (t - 0.5).abs() < 0.018 { 0.0 } else { t * 2.0 - 1.0 };
        match s {
            Sl::Tint => self.look.adj.tint = mid(t),
            Sl::Shadows => self.look.adj.shadows = mid(t),
            Sl::Lights => self.look.adj.lights = mid(t),
            Sl::Sharp => self.look.adj.sharp = t,
            Sl::Noise => self.look.adj.noise = t,
            Sl::Angle => {
                let v = ((t * 60.0 - 30.0) * 10.0).round() / 10.0;
                let v = if self.v.fh != self.v.fv { -v } else { v };
                if let Some(c) = self.crop.as_mut() {
                    c.angle = v;
                }
                self.crop_settle();
            }
            Sl::Curve(i) => {
                let q = &mut self.look.curves[self.sd.ch as usize & 3][i as usize % 5];
                *q = if (t - FLAT[i as usize % 5]).abs() < 0.012 { FLAT[i as usize % 5] } else { t };
            }
            Sl::MarkSize => {
                self.sd.size = t;
                if self.sd.sel.is_some() {
                    self.snap(hash(&("isaret boyu", self.sd.sel)));
                    if let Some(m) = self.sel_mark() {
                        m.size = t;
                    }
                }
            }
            Sl::SpotSize => self.sd.spot = t,
            Sl::WaterSize | Sl::WaterAlpha => {
                if let Some(w) = self.look.water.as_mut() {
                    if s == Sl::WaterSize { w.size = t } else { w.alpha = t }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ komutlar
    fn preset_list(&self) -> Vec<(String, Look)> {
        built_in().into_iter().chain(self.sd.presets.v.iter().cloned()).collect()
    }
    pub fn ed(&mut self, e: Ed) {
        if self.video && !matches!(e, Ed::ForBatch(_)) {
            return;
        }
        match e {
            Ed::Undo => self.history(true),
            Ed::Redo => self.history(false),
            Ed::CropOk => self.crop_apply(),
            Ed::Shape(s) => {
                self.sd.brush = if self.sd.brush == Brush::Mark(s) { Brush::None } else { Brush::Mark(s) };
                self.sd.sel = None;
                self.picking = false;
            }
            Ed::Add => {
                let s = if let Brush::Mark(s) = self.sd.brush { s } else { Shape::Arrow };
                let (a, z) = (self.area(), self.dims().map_or(1.0, |d| d.0.min(d.1)) * self.v.z / self.g.scale * 0.15);
                let z = z.clamp(20.0, a.w.min(a.h) * 0.3);
                let (Some(p), Some(q)) = (self.to_photo(a.cx() - z, a.cy() - z * 0.6), self.to_photo(a.cx() + z, a.cy() + z * 0.6)) else { return };
                let mid = self.to_photo(a.cx(), a.cy()).unwrap_or(p);
                self.add_mark(s, if s.dot() { mid } else { p }, if s.dot() { mid } else { q });
            }
            Ed::Sel(i) => self.sd.sel = if self.sd.sel == Some(i) { None } else { Some(i) },
            Ed::Del => {
                if let Some(i) = self.sd.sel.take().filter(|i| *i < self.look.marks.len()) {
                    self.snap(0);
                    self.look.marks.remove(i);
                }
            }
            Ed::Color(c) => {
                self.sd.color = c;
                if self.sd.sel.is_some() {
                    self.snap(0);
                    if let Some(m) = self.sel_mark() {
                        m.color = c;
                    }
                }
            }
            Ed::Text => {
                let t = self.sel_mark().filter(|m| m.shape == Shape::Text).map(|m| m.text.clone());
                if let Some(t) = t {
                    self.sd.text_at = None;
                    self.ask_text(Ask::Mark, t);
                }
            }
            Ed::Spot(eye) => {
                self.sd.brush = if self.sd.brush == Brush::Spot(eye) { Brush::None } else { Brush::Spot(eye) };
                self.picking = false;
            }
            Ed::Auto => {
                let Some(c) = self.cur().map(|c| duzelt::mean(&c.pix)) else { return };
                self.neutral(c);
            }
            Ed::Grey => {
                self.sd.brush = if self.sd.brush == Brush::Grey { Brush::None } else { Brush::Grey };
                self.picking = false;
            }
            Ed::Curve(c) => self.sd.ch = c,
            Ed::CurveFlat => {
                self.snap(0);
                self.look.curves = [FLAT; 4];
            }
            Ed::Preset(i) => {
                let Some((n, l)) = self.preset_list().into_iter().nth(i) else { return };
                self.snap(0);
                // Kırpma, rötuş ve işaretler fotoğrafa özeldir; onlara dokunulmaz.
                (self.look.adj, self.look.curves) = (l.adj, l.curves);
                if l.water.is_some() {
                    self.look.water = l.water;
                }
                self.say(trf!("“{n}” uygulandı", "“{n}” applied"));
            }
            Ed::PresetSave => self.ask_text(Ask::Preset, String::new()),
            Ed::PresetDrop => {
                let Some(n) = self.preset_now().map(|p| p.0) else { return };
                match self.sd.presets.edit(|v| v.retain(|p| p.0 != n)) {
                    Ok(()) => self.say(trf!("“{n}” hazır ayarı silindi", "Preset “{n}” deleted")),
                    Err(e) => self.oops(trf!("Hazır ayar silinemedi: {e}", "The preset couldn't be deleted: {e}")),
                }
            }
            Ed::ForBatch(i) => {
                self.sd.for_batch = self.preset_list().into_iter().nth(i);
                self.act(Act::Menu(Menu::Batch));
            }
            Ed::Water => {
                self.snap(0);
                if self.look.water.take().is_none() {
                    let t = self.st.get("filigran").unwrap_or("").trim().to_string();
                    let (n, f) = (|k: &str, d: f64| self.st.num(k, d), |v: f64| v.clamp(0.0, 1.0) as f32);
                    let w = Water { at: (n("filigran_yer", 8.0) as u8).min(8), color: (n("filigran_renk", 6.0) as u8).min(7), size: f(n("filigran_boy", 0.25)), alpha: f(n("filigran_koyuluk", 0.6)), text: t.clone() };
                    self.look.water = Some(w);
                    if t.is_empty() {
                        self.ask_text(Ask::Water, String::new());
                    }
                }
            }
            Ed::WaterText => {
                let t = self.look.water.as_ref().map(|w| w.text.clone()).unwrap_or_default();
                self.ask_text(Ask::Water, t);
            }
            Ed::WaterAt(_) | Ed::WaterColor(_) => {
                self.snap(0);
                let Some(w) = self.look.water.as_mut() else { return };
                match e {
                    Ed::WaterAt(n) => w.at = n,
                    Ed::WaterColor(n) => w.color = n,
                    _ => {}
                }
                self.keep_water();
            }
        }
    }
    /// Toplu dönüştürme menüsündeki hazır ayarlar.
    pub fn batch_presets(&self) -> Vec<Btn> {
        let now = self.sd.for_batch.as_ref().map(|p| &p.0);
        let mut v = vec![bo(tr("Hazır ayar uygulama", "Don't apply a preset"), Act::Ed(Ed::ForBatch(usize::MAX)), now.is_none())];
        v.extend(self.preset_list().into_iter().enumerate().map(|(i, p)| { let on = now == Some(&p.0); bo(trf!("Hazır ayar: {}", "Preset: {}", p.0), Act::Ed(Ed::ForBatch(i)), on) }));
        v
    }
    /// Son kullanılan filigran sonraki fotoğraflarda hazır gelir.
    pub fn keep_water(&mut self) {
        if let Some(w) = self.look.water.clone() {
            self.st.set("filigran", w.text.replace(['\r', '\n'], " "));
            self.st.set("filigran_yer", w.at);
            self.st.set("filigran_renk", w.color);
            self.st.set("filigran_boy", format!("{:.2}", w.size));
            self.st.set("filigran_koyuluk", format!("{:.2}", w.alpha));
        }
    }
    fn neutral(&mut self, c: [f32; 3]) {
        self.snap(0);
        (self.look.adj.temp, self.look.adj.tint) = duzelt::balance(c);
        self.say(tr("Beyaz dengesi ayarlandı", "White balance adjusted"));
    }
    /// Etkin ton ayarlarına birebir uyan kayıtlı hazır ayar.
    fn preset_now(&self) -> Option<(String, Look)> {
        self.sd.presets.v.iter().find(|p| p.1.adj == self.look.adj && p.1.curves == self.look.curves && (p.1.water.is_none() || p.1.water == self.look.water)).cloned()
    }
    fn ask_text(&mut self, a: Ask, t: String) {
        self.ask_for = a;
        let n = t.chars().count();
        self.url = Some(Field { text: t, caret: n, all: n > 0 });
    }
    /// Metin penceresinden gelen yanıt; `false` ise pencere açık kalır.
    pub fn ed_text(&mut self, a: Ask, s: &str) -> bool {
        let s = s.trim().to_string();
        if s.is_empty() && a != Ask::Water {
            self.oops(tr("Bir şey yazın", "Type something"));
            return false;
        }
        match a {
            Ask::Mark => match self.sd.text_at.take() {
                Some(p) => {
                    self.snap(0);
                    self.look.marks.push(Mark { shape: Shape::Text, a: p, b: p, color: self.sd.color, size: self.sd.size, text: s, n: 0 });
                    self.sd.sel = Some(self.look.marks.len() - 1);
                }
                None => {
                    self.snap(0);
                    if let Some(m) = self.sel_mark() {
                        m.text = s;
                    }
                }
            },
            Ask::Water => {
                self.snap(0);
                if s.is_empty() {
                    self.look.water = None;
                } else if let Some(w) = self.look.water.as_mut() {
                    w.text = s;
                    self.keep_water();
                }
            }
            _ => {
                let s = s.replace('\t', " ");
                let l = self.look.portable();
                if l.is_zero() {
                    self.oops(tr("Kaydedilecek ışık, renk ya da filigran ayarı yok", "There are no light, color or watermark settings to save"));
                    return true;
                }
                if built_in().iter().any(|p| p.0 == s) {
                    self.oops(tr("Bu ad hazır gelen bir ayarın adı, başka bir ad yazın", "That's the name of a built-in preset; type another name"));
                    return false;
                }
                match self.sd.presets.edit(|v| match v.iter_mut().find(|p| p.0 == s) {
                    Some(p) => p.1 = l,
                    None => v.push((s.clone(), l)),
                }) {
                    Ok(()) => self.say(trf!("“{s}” kaydedildi; başka fotoğraflarda ve toplu dönüştürmede kullanabilirsiniz", "“{s}” saved; you can use it on other photos and in batch conversion")),
                    Err(e) => self.oops(trf!("Hazır ayar kaydedilemedi: {e}", "The preset couldn't be saved: {e}")),
                }
            }
        }
        true
    }

    // ------------------------------------------------------------ fare ve klavye
    /// Açık bölüme göre etkin araç.
    pub fn brush(&self) -> Brush {
        let on = self.screen == Screen::View && !self.video && self.crop.is_none() && self.cmp.is_none() && self.cur().is_some();
        match (self.sd.brush, self.panel) {
            (b @ Brush::Mark(_), Some(Tab::Mark)) if on => b,
            (b @ (Brush::Spot(_) | Brush::Grey), Some(Tab::Edit)) if on => b,
            _ => Brush::None,
        }
    }
    fn marking(&self) -> bool {
        self.panel == Some(Tab::Mark) && self.screen == Screen::View && !self.video && self.crop.is_none() && self.cmp.is_none()
    }
    fn add_mark(&mut self, s: Shape, a: (f32, f32), b: (f32, f32)) {
        if s == Shape::Text {
            self.sd.text_at = Some(a);
            return self.ask_text(Ask::Mark, String::new());
        }
        self.snap(0);
        let n = self.look.marks.iter().filter(|m| m.shape == Shape::Num).map(|m| m.n).max().unwrap_or(0) + 1;
        self.look.marks.push(Mark { shape: s, a, b, color: self.sd.color, size: self.sd.size, text: String::new(), n });
        self.sd.sel = Some(self.look.marks.len() - 1);
    }
    /// Noktadaki işaret; üstteki önce.
    fn mark_at(&self, x: f32, y: f32) -> Option<usize> {
        let (map, unit) = self.placing()?;
        let (p, k) = (Place { map: &map, unit }, self.g.kit());
        self.look.marks.iter().enumerate().rev().find(|(_, m)| {
            if m.shape == Shape::Arrow {
                let (a, b) = (map(m.a), map(m.b));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0.0, 1.0);
                return ((a.0 + dx * t - x).powi(2) + (a.1 + dy * t - y).powi(2)).sqrt() < 8.0 + unit * 6.0 * m.size;
            }
            let q = k.bounds(m, &p);
            q.inset(-5.0).has((x, y))
        }).map(|m| m.0)
    }
    /// Tuvale basıldı; düzenleme aracı ilgilendiyse sürükleme başlar.
    pub fn ed_down(&mut self, x: f32, y: f32) -> Option<Drag> {
        let brush = self.brush();
        let p = self.to_photo(x, y)?;
        let inside = (0.0..=1.0).contains(&p.0) && (0.0..=1.0).contains(&p.1);
        match brush {
            Brush::Spot(eye) if inside => {
                self.snap(0);
                let q = self.spot_r();
                self.look.spots.push(Spot { x: p.0, y: p.1, r: q, eye });
                return Some(Drag::None);
            }
            Brush::Grey if inside => {
                if let Some(c) = self.base_at(p) {
                    self.neutral(c);
                    self.sd.brush = Brush::None;
                }
                return Some(Drag::None);
            }
            _ => {}
        }
        if !self.marking() {
            return None;
        }
        let drag = |s: &mut Self, w: Pull, i: usize| {
            s.sd.from = (s.look.marks[i].a, s.look.marks[i].b);
            Some(Drag::Mark(w, (x, y)))
        };
        if let Some(i) = self.sd.sel.filter(|i| *i < self.look.marks.len()) {
            let (map, _) = self.placing()?;
            let m = &self.look.marks[i];
            let near = |q: (f32, f32)| (q.0 - x).abs() < 9.0 && (q.1 - y).abs() < 9.0;
            if !m.shape.dot() && (near(map(m.b)) || near(map(m.a))) {
                let end = near(map(m.b));
                self.snap(0);
                return drag(self, Pull::End(i, end), i);
            }
        }
        if let Some(i) = self.mark_at(x, y) {
            self.sd.sel = Some(i);
            self.snap(0);
            return drag(self, Pull::Move(i), i);
        }
        self.sd.sel = None;
        let Brush::Mark(s) = brush else { return None };
        self.add_mark(s, p, p);
        if s.dot() {
            return Some(Drag::None);
        }
        let i = self.look.marks.len() - 1;
        drag(self, Pull::New(i), i)
    }
    /// Yazıya çift tıklama metni düzenler; araç seçiliyken çift tıklama yakınlaştırmaz.
    pub fn ed_double(&mut self, x: f32, y: f32) -> bool {
        if self.picking || !self.hit((x, y)).is_some_and(|h| h.act == Act::Canvas) {
            return false;
        }
        if let Some(i) = if self.marking() { self.mark_at(x, y) } else { None } {
            self.sd.sel = Some(i);
            self.ed(Ed::Text);
            return true;
        }
        if self.brush() == Brush::None {
            return false;
        }
        self.mouse_down(x, y);
        true
    }
    pub fn ed_drag(&mut self, w: Pull, at: (f32, f32)) {
        let ((x, y), (a, b)) = (self.mouse, self.sd.from);
        let (Some(p), Some(q)) = (self.to_photo(x, y), self.to_photo(at.0, at.1)) else { return };
        let (Pull::New(i) | Pull::Move(i) | Pull::End(i, _)) = w;
        let Some(m) = self.look.marks.get_mut(i) else { return };
        match w {
            Pull::New(_) | Pull::End(_, true) => m.b = p,
            Pull::End(_, false) => m.a = p,
            Pull::Move(_) => {
                let d = (p.0 - q.0, p.1 - q.1);
                (m.a, m.b) = ((a.0 + d.0, a.1 + d.1), (b.0 + d.0, b.1 + d.1));
            }
        }
    }
    pub fn ed_drop(&mut self, w: Pull, at: (f32, f32)) {
        let small = (self.mouse.0 - at.0).abs() + (self.mouse.1 - at.1).abs() < 5.0;
        if let (Pull::New(i), true) = (w, small) {
            // Yanlışlıkla tıklama işaret bırakmaz.
            self.look.marks.truncate(i);
            self.sd.past.undo.pop();
            self.sd.sel = None;
        }
        self.sd.tag.0 = 0;
    }
    fn spot_r(&self) -> f32 {
        0.003 + 0.05 * self.sd.spot * self.sd.spot
    }
    /// Düzeltilmemiş görüntüde noktanın çevresinin ortalama rengi (R, G, B).
    fn base_at(&self, p: (f32, f32)) -> Option<[f32; 3]> {
        let q = &self.cur()?.pix;
        let (cx, cy) = ((p.0 * q.w as f32) as i32, (p.1 * q.h as f32) as i32);
        let (mut s, mut n) = ([0f32; 3], 0f32);
        for y in (cy - 2).max(0)..=(cy + 2).min(q.h as i32 - 1) {
            for x in (cx - 2).max(0)..=(cx + 2).min(q.w as i32 - 1) {
                let i = (y as usize * q.w as usize + x as usize) * 4;
                (0..3).for_each(|k| s[k] += q.data[i + 2 - k] as f32);
                n += 1.0;
            }
        }
        (n > 0.0).then(|| s.map(|v| v / n))
    }
    pub fn ed_key(&mut self, vk: u16, shift: bool) -> bool {
        if vk == 0x1B && self.brush() != Brush::None {
            self.sd.brush = Brush::None;
            return true;
        }
        if !self.marking() {
            return false;
        }
        let Some(i) = self.sd.sel.filter(|i| *i < self.look.marks.len()) else { return false };
        match vk {
            0x2E | 0x08 => self.ed(Ed::Del),
            0x1B => self.sd.sel = None,
            0x0D if self.look.marks[i].shape == Shape::Text => self.ed(Ed::Text),
            0x25..=0x28 => {
                // Ekrandaki yöne göre; Shift ikinci ucu oynatır.
                let (dx, dy) = [(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)][vk as usize - 0x25];
                let Some((map, _)) = self.placing() else { return true };
                let end = shift && !self.look.marks[i].shape.dot();
                self.snap(hash(&("isaret yeri", i, end)));
                let m = self.look.marks[i].clone();
                let go = |s: &Self, p| { let q = map(p); s.to_photo(q.0 + dx * 4.0, q.1 + dy * 4.0).unwrap_or(p) };
                let (a, b) = (if end { m.a } else { go(self, m.a) }, go(self, m.b));
                (self.look.marks[i].a, self.look.marks[i].b) = (a, b);
            }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------ çizim
    /// Seçim çerçevesi, tutamaçlar ve fırça halkası.
    pub fn paint_tools(&mut self) {
        let Some((map, unit)) = self.placing() else { return };
        let ac = self.g.theme.accent;
        if let (true, Some(m)) = (self.marking(), self.sd.sel.and_then(|i| self.look.marks.get(i)).cloned()) {
            let q = self.g.kit().bounds(&m, &Place { map: &map, unit });
            if m.shape != Shape::Arrow {
                self.g.ring(q.inset(-3.0), 3.0, WHITE.a(0.9), 2.5);
                self.g.ring(q.inset(-3.0), 3.0, ac, 1.2);
            }
            if !m.shape.dot() {
                for p in [map(m.a), map(m.b)] {
                    self.g.circle(p.0, p.1, 7.0, WHITE);
                    self.g.circle(p.0, p.1, 5.0, ac);
                }
            }
        }
        let over = self.inside && self.hit(self.mouse).is_some_and(|h| h.act == Act::Canvas);
        if let (Brush::Spot(_), true) = (self.brush(), over) {
            let q = self.spot_r() * unit * 1000.0;
            let (x, y) = self.mouse;
            self.g.ring(r(x - q, y - q, q * 2.0, q * 2.0), q, BLACK.a(0.6), 2.5);
            self.g.ring(r(x - q, y - q, q * 2.0, q * 2.0), q, WHITE, 1.2);
        }
    }
    fn swatches(&mut self, x: f32, y: f32, w: f32, cur: u8, f: fn(u8) -> Ed) -> f32 {
        let s = w / 8.0;
        for (i, c) in COLORS.iter().enumerate() {
            let a = r(x + s * i as f32, y, s, 32.0);
            let act = Act::Ed(f(i as u8));
            let h = self.hov(a, &act).min(1.0);
            let q = 10.5 + h;
            self.g.circle(a.cx(), a.cy(), q, C::hex(*c));
            let l = self.g.theme.line;
            self.g.ring(r(a.cx() - q, a.cy() - q, q * 2.0, q * 2.0), q, l.a(0.35), 1.0);
            if cur == i as u8 {
                let t = self.g.theme.accent;
                self.g.ring(r(a.cx() - 14.0, a.cy() - 14.0, 28.0, 28.0), 14.0, t, 2.2);
            }
            self.hot(a, act, color_name(i as u8));
            self.hot_on(false, cur == i as u8);
        }
        y + 38.0
    }
    pub fn undo_row(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let (u, d) = (self.sd.past.undo.len(), self.sd.past.redo.len());
        let n = |l: &str, n: usize| if n > 0 { format!("{l} ({n})") } else { l.into() };
        self.p_btns(x, y, w, &[b(n(tr("Geri al", "Undo"), u), Act::Ed(Ed::Undo)), b(n(tr("Yinele", "Redo"), d), Act::Ed(Ed::Redo)), b(tr("Sıfırla", "Reset"), Act::ResetEdit)])
    }
    pub fn paint_hist(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let Some(v) = self.live_hist().copied() else { return };
        let f = self.g.theme.fill;
        self.g.round(r(x, y, w, h), 8.0, f);
        for (k, c) in [(0usize, 0xff453au32), (1, 0x30d158), (2, 0x0a84ff)] {
            let mut p = vec![(x, y + h)];
            p.extend((0..128).map(|i| (x + w * i as f32 / 127.0, y + h - (v[k][i * 2].max(v[k][i * 2 + 1])) * (h - 4.0))));
            p.push((x + w, y + h));
            self.g.poly(&p, C::hex(c).a(0.42));
        }
    }
    /// Eğri alanı: beş tutamaç yukarı aşağı sürüklenir, oklarla da değişir.
    fn curve_box(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let ch = self.sd.ch as usize & 3;
        let v: Vec<Btn> = [tr("Işık", "Light"), tr("Kırmızı", "Red"), tr("Yeşil", "Green"), tr("Mavi", "Blue")].iter().enumerate().map(|(i, l)| bo(*l, Act::Ed(Ed::Curve(i as u8)), ch == i)).collect();
        self.seg(r(x, y, w, 30.0), &v);
        let a = r(x, y + 40.0, w, 170.0);
        let g = a.inset(12.0);
        self.sd.curve_y = (g.y, g.h);
        self.paint_hist(a.x, a.y, a.w, a.h);
        let (f2, t) = (self.g.theme.fill2, self.g.theme.text);
        for i in 1..4 {
            let q = i as f32 / 4.0;
            self.g.line(g.x + g.w * q, g.y, g.x + g.w * q, g.bottom(), f2, 0.7);
            self.g.line(g.x, g.y + g.h * q, g.right(), g.y + g.h * q, f2, 0.7);
        }
        let c = self.look.curves[ch];
        let col = [t, C::hex(0xff453a), C::hex(0x30d158), C::hex(0x0a84ff)][ch];
        let at = |q: f32| (g.x + g.w * q, g.bottom() - g.h * duzelt::curve_at(&c, q));
        for i in 0..64 {
            let (p, q) = (at(i as f32 / 64.0), at((i + 1) as f32 / 64.0));
            self.g.line(p.0, p.1, q.0, q.1, col, 2.0);
        }
        for i in 0..5u8 {
            let (px, py) = at(i as f32 / 4.0);
            let q = r(g.x + g.w * (i as f32 - 0.5) / 4.0, g.y, g.w / 4.0, g.h);
            let act = Act::Slide(Sl::Curve(i));
            let h = self.hov(q, &act).min(1.0);
            self.g.circle(px, py, 7.0 + h, WHITE);
            self.g.circle(px, py, 5.0 + h, col);
            self.hot(q, act, [tr("Siyahlar", "Blacks"), tr("Gölgeler", "Shadows"), tr("Orta tonlar", "Midtones"), tr("Işıklar", "Highlights"), tr("Beyazlar", "Whites")][i as usize]);
        }
        let y = a.bottom() + 8.0;
        if self.look.curves != [FLAT; 4] { self.p_btns(x, y, w, &[b(tr("Eğrileri düzleştir", "Flatten the curves"), Act::Ed(Ed::CurveFlat))]) } else { y }
    }
    pub fn edit_tools(&mut self, x: f32, y: f32, w: f32) -> f32 {
        self.paint_hist(x, y + 4.0, w, 64.0);
        let mut y = self.undo_row(x, y + 78.0, w);
        y = self.p_title(x, y - 6.0, w, tr("Yön ve kırpma", "Orientation and crop"));
        y = self.p_btns(x, y, w, &[b(tr("Sola", "Left"), Act::Rot(-1)), b(tr("Sağa", "Right"), Act::Rot(1)), bo(tr("Yatay ayna", "Flip horizontal"), Act::Flip(true), self.v.fh), bo(tr("Dikey ayna", "Flip vertical"), Act::Flip(false), self.v.fv), b(tr("Kırp ve ufku düzelt…", "Crop and straighten…"), Act::Crop)]);
        y = self.p_title(x, y, w, tr("Işık", "Light"));
        for (l, s) in [(tr("Pozlama", "Exposure"), Sl::Exposure), (tr("Kontrast", "Contrast"), Sl::Contrast), (tr("Işıklar", "Highlights"), Sl::Lights), (tr("Gölgeler", "Shadows"), Sl::Shadows)] {
            y = self.p_slider(x, y, w, l, s);
        }
        y = self.p_title(x, y, w, tr("Renk", "Color"));
        for (l, s) in [(tr("Doygunluk", "Saturation"), Sl::Saturation), (tr("Sıcaklık", "Warmth"), Sl::Temp), (tr("Ton (yeşil–macenta)", "Tint (green–magenta)"), Sl::Tint)] {
            y = self.p_slider(x, y, w, l, s);
        }
        let grey = self.sd.brush == Brush::Grey;
        y = self.p_btns(x, y, w, &[b(tr("Otomatik beyaz dengesi", "Auto white balance"), Act::Ed(Ed::Auto)), bo(tr("Gri nokta seç", "Pick a gray point"), Act::Ed(Ed::Grey), grey)]);
        if grey {
            y = self.p_note(x, y, w, tr("Fotoğrafta gri ya da beyaz olması gereken bir yere tıklayın.", "Click something in the photo that should be gray or white."));
        }
        y = self.p_title(x, y, w, tr("Ayrıntı", "Detail"));
        y = self.p_slider(x, y, w, tr("Keskinlik", "Sharpness"), Sl::Sharp);
        y = self.p_slider(x, y, w, tr("Gürültü azaltma", "Noise reduction"), Sl::Noise);
        y = self.p_title(x, y, w, tr("Eğriler", "Curves"));
        y = self.curve_box(x, y, w);
        y = self.p_title(x, y, w, tr("Rötuş", "Retouch"));
        let sp = self.sd.brush;
        y = self.p_btns(x, y, w, &[bo(tr("Leke gider", "Remove spots"), Act::Ed(Ed::Spot(false)), sp == Brush::Spot(false)), bo(tr("Kırmızı göz", "Red eye"), Act::Ed(Ed::Spot(true)), sp == Brush::Spot(true))]);
        if let Brush::Spot(eye) = sp {
            y = self.p_slider(x, y, w, tr("Fırça boyu", "Brush size"), Sl::SpotSize);
            y = self.p_note(x, y, w, if eye { tr("Halkayı göz bebeğine getirip tıklayın.", "Place the ring over the pupil and click.") } else { tr("Halkayı lekeden biraz büyük tutup tıklayın. Çevresi benzeyen bir parçayla kapatılır.", "Keep the ring slightly larger than the spot and click. It's covered with a similar nearby patch.") });
        }
        y = self.p_title(x, y, w, tr("Hazır ayarlar", "Presets"));
        let v: Vec<Btn> = self.preset_list().into_iter().enumerate().map(|(i, p)| bo(p.0, Act::Ed(Ed::Preset(i)), p.1.adj == self.look.adj && p.1.curves == self.look.curves)).collect();
        y = self.p_btns(x, y, w, &v);
        let mut v = vec![b(tr("Bu ayarları adla kaydet…", "Save these settings…"), Act::Ed(Ed::PresetSave))];
        if let Some((n, _)) = self.preset_now() {
            v.push(b(trf!("“{n}” ayarını sil", "Delete “{n}”"), Act::Ed(Ed::PresetDrop)));
        }
        self.p_btns(x, y, w, &v)
    }
    pub fn mark_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.undo_row(x, y + 2.0, w);
        y = self.p_title(x, y - 6.0, w, tr("İşaret ekle", "Add a mark"));
        let cur = self.sd.brush;
        let v: Vec<Btn> = Shape::ALL.iter().map(|s| bo(s.label(), Act::Ed(Ed::Shape(*s)), cur == Brush::Mark(*s))).collect();
        y = self.p_btns(x, y, w, &v);
        if let Brush::Mark(s) = cur {
            y = self.p_note(x, y, w, if s.dot() { tr("Fotoğrafta koymak istediğiniz yere tıklayın.", "Click where you want it on the photo.") } else { tr("Fotoğrafın üstünde sürükleyerek çizin.", "Drag on the photo to draw.") });
            y = self.p_btns(x, y, w, &[b(tr("Ortaya koy", "Place in the center"), Act::Ed(Ed::Add))]);
        }
        let sel = self.sd.sel.and_then(|i| self.look.marks.get(i)).cloned();
        let shape = sel.as_ref().map(|m| m.shape).or(if let Brush::Mark(s) = cur { Some(s) } else { None });
        if shape.is_some_and(|s| !matches!(s, Shape::Pixel | Shape::Blur)) {
            y = self.swatches(x, y, w, sel.as_ref().map_or(self.sd.color, |m| m.color), Ed::Color);
        }
        if shape.is_some_and(|s| !s.hides() && s != Shape::High) {
            y = self.p_slider(x, y, w, if shape.is_some_and(|s| s.dot()) { tr("Boy", "Size") } else { tr("Kalınlık", "Thickness") }, Sl::MarkSize);
        }
        if shape.is_some_and(|s| s.hides()) || self.look.hides() {
            y = self.p_note(x, y, w, tr("Örtülen yerin yeni rengi yalnız çevresinden üretilir; kaydedilen kopyadan geri getirilemez. Kopyaya küçük resim ve çekim bilgisi de yazılmaz. Özgün dosya olduğu gibi kalır.", "The covered area is recolored only from its surroundings, so it can't be recovered from the saved copy. The copy also has no thumbnail or shot details. The original file stays as it is."));
        }
        if !self.look.marks.is_empty() {
            y = self.p_title(x, y, w, tr("İşaretler", "Marks"));
            let v: Vec<(String, bool)> = self.look.marks.iter().enumerate().map(|(i, m)| (match m.shape {
                Shape::Text => format!("{}. {}: {}", i + 1, m.shape.label(), m.text),
                Shape::Num => format!("{}. {} {}", i + 1, m.shape.label(), m.n),
                _ => format!("{}. {}", i + 1, m.shape.label()),
            }, self.sd.sel == Some(i))).collect();
            for (i, (l, on)) in v.into_iter().enumerate() {
                self.tbtn(r(x, y, w, 28.0), &l, Act::Ed(Ed::Sel(i)), on, false);
                self.hot_on(false, on);
                y += 32.0;
            }
            if let Some(m) = &sel {
                let mut v = vec![b(tr("Sil  Del", "Delete  Del"), Act::Ed(Ed::Del))];
                if m.shape == Shape::Text {
                    v.insert(0, b(tr("Metni değiştir…", "Change the text…"), Act::Ed(Ed::Text)));
                }
                y = self.p_btns(x, y, w, &v);
                y = self.p_note(x, y, w, if m.shape.dot() { tr("Oklar seçili işareti taşır.", "The arrow keys move the selected mark.") } else { tr("Oklar seçili işareti taşır, Shift+oklar boyunu değiştirir.", "The arrow keys move the selected mark; Shift+arrows resize it.") });
            }
        }
        y = self.p_title(x, y, w, tr("Filigran", "Watermark"));
        let water = self.look.water.clone();
        y = self.p_toggle(x, y, w, tr("Filigran ekle", "Add a watermark"), water.is_some(), Act::Ed(Ed::Water));
        if let Some(q) = water {
            y = self.p_btns(x, y, w, &[b(if q.text.is_empty() { tr("Yazıyı girin…", "Enter the text…").into() } else { trf!("“{}” yazısını değiştir…", "Change “{}”…", q.text) }, Act::Ed(Ed::WaterText))]);
            y = self.swatches(x, y, w, q.color, Ed::WaterColor);
            y = self.p_slider(x, y, w, tr("Yazı boyu", "Text size"), Sl::WaterSize);
            y = self.p_slider(x, y, w, tr("Koyuluk", "Opacity"), Sl::WaterAlpha);
            let n = [tr("Sol üst", "Top left"), tr("Üst", "Top"), tr("Sağ üst", "Top right"), tr("Sol", "Left"), tr("Orta", "Center"), tr("Sağ", "Right"), tr("Sol alt", "Bottom left"), tr("Alt", "Bottom"), tr("Sağ alt", "Bottom right")];
            for i in 0..3 {
                let v: Vec<Btn> = (0..3).map(|j| bo(n[i * 3 + j], Act::Ed(Ed::WaterAt((i * 3 + j) as u8)), q.at as usize == i * 3 + j)).collect();
                self.seg(r(x, y, w, 30.0), &v);
                y += 34.0;
            }
            y += 8.0;
        }
        self.tbtn(r(x, y + 4.0, w, 34.0), tr("Kopyasını kaydet…", "Save a copy…"), Act::Export, false, true);
        self.p_note(x, y + 48.0, w, tr("Özgün dosya değişmez, kopya oluşturulur. Biçim ve kalite Düzenle bölümünde.", "The original stays unchanged; a copy is created. Format and quality are under Edit."))
    }
    /// Görüntünün altındaki kısa komut çubuğu görünsün mü?
    pub fn edit_pill(&self) -> bool {
        !self.video && self.crop.is_none() && self.cmp.is_none() && self.edited() && self.cur().is_some() && !matches!(self.panel, Some(Tab::Edit | Tab::Draw | Tab::Mark))
    }
    pub fn save_pill(&mut self) {
        if !self.edit_pill() {
            return;
        }
        let a = self.area();
        // Yalnız yön değiştiyse JPEG'e kayıpsız yazılabilir.
        let turn = self.look.is_zero() && self.kind() == crate::formats::Kind::Jpeg;
        let up = if self.anim.as_ref().is_some_and(|a| a.frames.len() > 1) { 100.0 } else { 50.0 };
        let bar = r(a.cx() - 150.0, a.bottom() - up, 300.0, 42.0);
        self.g.panel(bar, 13.0, 1.0, true);
        self.hot(bar, Act::Block, "");
        self.tbtn(r(bar.x + 6.0, bar.y + 6.0, 88.0, 30.0), tr("Sıfırla", "Reset"), Act::ResetEdit, false, false);
        if turn {
            self.tbtn(r(bar.x + 100.0, bar.y + 6.0, 194.0, 30.0), tr("Yönü dosyaya kaydet", "Save orientation to the file"), Act::SaveRot, false, true);
        } else {
            self.tbtn(r(bar.x + 100.0, bar.y + 6.0, 194.0, 30.0), tr("Kopyasını kaydet…", "Save a copy…"), Act::Export, false, true);
        }
    }
    pub fn tool_icons(&self) -> (&'static str, Act, &'static str, bool) {
        (icons::MARKER, Act::Panel(Tab::Mark), tr("İşaretle  M", "Mark up  M"), self.panel == Some(Tab::Mark))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_survive_unreadable_files_and_unknown_lines() {
        let d = std::env::temp_dir().join(format!("better-hazir-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("hazir.tsv"), "Eski\tpoz=0.5\nGelecek\tyeni=3;poz=1\n").unwrap();
        let mut p = Presets::load(&d);
        assert_eq!(p.v.len(), 1);
        // Başka pencere araya bir ayar ekledi
        let mut q = Presets::load(&d);
        q.edit(|v| v.push(("Öteki".into(), built_in()[1].1.clone()))).unwrap();
        p.edit(|v| v.push(("Benim".into(), built_in()[0].1.clone()))).unwrap();
        let r = Presets::load(&d);
        assert_eq!(r.v.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["Eski", "Öteki", "Benim"]);
        assert!(std::fs::read_to_string(d.join("hazir.tsv")).unwrap().contains("Gelecek\tyeni=3;poz=1"));
        let before = std::fs::read(d.join("hazir.tsv")).unwrap();
        crate::guvenli::unreadable(&d.join("hazir.tsv"), || assert!(p.edit(|v| v.clear()).is_err()));
        assert!(std::fs::read(d.join("hazir.tsv")).unwrap() == before && p.v.len() == 3);
        let _ = std::fs::remove_dir_all(&d);
    }
}
