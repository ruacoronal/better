//! Çizim bölümü: fırça, şekil, renk ve katman seçimi; fare ve basınçlı kalemle çizme.
//! Çizginin kendisi `cizim.rs`te çizilir; geri alma ve kaydetme `studyo.rs`tekiyle ortaktır.
use crate::app::*;
use crate::cizim::{Canvas, Map, Nib, Stroke, MAX_LAYERS, REST};
use crate::dil::tr;
use crate::gfx::*;
use crate::app::CKey;
use crate::trf;
use crate::ui::{b, bo, Btn};
use std::collections::HashMap;
use std::sync::Arc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Form {
    Free,
    Line,
    Arrow,
    Rect,
    Oval,
}
impl Form {
    const ALL: [Form; 5] = [Form::Free, Form::Line, Form::Arrow, Form::Rect, Form::Oval];
    fn label(self) -> &'static str {
        match self {
            Form::Free => tr("Serbest", "Freehand"),
            Form::Line => tr("Çizgi", "Line"),
            Form::Arrow => tr("Ok", "Arrow"),
            Form::Rect => tr("Dikdörtgen", "Rectangle"),
            Form::Oval => tr("Elips", "Ellipse"),
        }
    }
}
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Dr {
    Nib(Nib),
    Form(Form),
    Color(u8),
    /// Rengi fotoğraftan alma aracı.
    Drop,
    Own,
    Mirror,
    /// Seçili şekli ortaya koyar (klavye için).
    Add,
    LayerAdd,
    LayerSel(u32),
    LayerHide(u32),
    LayerMove(bool),
    LayerDel,
}
pub const INKS: [u32; 24] = [
    0xff3b30, 0xff9500, 0xffcc00, 0x34c759, 0x0a84ff, 0xaf52de, 0xffffff, 0x000000, //
    0xff2d55, 0xffb340, 0xffe680, 0x00c7be, 0x5ac8fa, 0x5856d6, 0xc7c7cc, 0x48484a, //
    0x8b1e1e, 0x8a4b08, 0xe8c39e, 0x1f6b3a, 0x123f8c, 0x4b1d6b, 0x8e8e93, 0x5b3a21,
];
fn ink_name(i: usize) -> String {
    let n = [
        tr("Kırmızı", "Red"), tr("Turuncu", "Orange"), tr("Sarı", "Yellow"), tr("Yeşil", "Green"), tr("Mavi", "Blue"), tr("Mor", "Purple"), tr("Beyaz", "White"), tr("Siyah", "Black"),
        tr("Pembe", "Pink"), tr("Açık turuncu", "Light orange"), tr("Açık sarı", "Light yellow"), tr("Turkuaz", "Teal"), tr("Açık mavi", "Light blue"), tr("Çivit", "Indigo"), tr("Açık gri", "Light gray"), tr("Koyu gri", "Dark gray"),
        tr("Koyu kırmızı", "Dark red"), tr("Kahverengi", "Brown"), tr("Ten rengi", "Skin tone"), tr("Koyu yeşil", "Dark green"), tr("Lacivert", "Navy"), tr("Koyu mor", "Dark purple"), tr("Gri", "Gray"), tr("Koyu kahve", "Dark brown"),
    ];
    n[i % 24].into()
}
fn to_hsv(c: u32) -> [f32; 3] {
    let v = [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0];
    let (hi, lo) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
    let d = hi - lo;
    let h = if d <= 0.0 { 0.0 } else if hi == v[0] { ((v[1] - v[2]) / d).rem_euclid(6.0) } else if hi == v[1] { (v[2] - v[0]) / d + 2.0 } else { (v[0] - v[1]) / d + 4.0 };
    [h / 6.0, if hi > 0.0 { d / hi } else { 0.0 }, hi]
}
fn from_hsv(c: [f32; 3]) -> u32 {
    let f = |n: f32| {
        let k = (n + c[0] * 6.0).rem_euclid(6.0);
        ((c[2] - c[2] * c[1] * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    f(5.0) << 16 | f(3.0) << 8 | f(1.0)
}
/// Şeklin noktaları. `asp`: fotoğrafın eni / boyu; `even` ile kare, daire ve 45 derecelik çizgi çıkar.
fn outline(f: Form, a: (f32, f32), b: (f32, f32), asp: f32, even: bool) -> Vec<(f32, f32, f32)> {
    let (mut dx, mut dy) = ((b.0 - a.0) * asp, b.1 - a.1);
    if even {
        if matches!(f, Form::Rect | Form::Oval) {
            let m = dx.abs().max(dy.abs());
            (dx, dy) = (m.copysign(dx), m.copysign(dy));
        } else {
            let (l, q) = (dx.hypot(dy), std::f32::consts::FRAC_PI_4);
            let t = (dy.atan2(dx) / q).round() * q;
            (dx, dy) = (l * t.cos(), l * t.sin());
        }
    }
    let at = |x: f32, y: f32| (a.0 + x / asp, a.1 + y, REST);
    match f {
        Form::Free => vec![],
        Form::Line => vec![at(0.0, 0.0), at(dx, dy)],
        Form::Arrow => {
            let l = dx.hypot(dy).max(1e-6);
            let (ux, uy, h) = (dx / l, dy / l, (l * 0.28).min(0.09));
            let wing = |s: f32| at(dx - ux * h - uy * h * 0.6 * s, dy - uy * h + ux * h * 0.6 * s);
            vec![at(0.0, 0.0), at(dx, dy), wing(1.0), at(dx, dy), wing(-1.0)]
        }
        Form::Rect => vec![at(0.0, 0.0), at(dx, 0.0), at(dx, dy), at(0.0, dy), at(0.0, 0.0)],
        Form::Oval => (0..=96).map(|i| { let (s, c) = (i as f32 / 96.0 * std::f32::consts::TAU).sin_cos(); at(dx * (0.5 + 0.5 * c), dy * (0.5 + 0.5 * s)) }).collect(),
    }
}

/// Çizim aracının durumu.
pub struct Draw {
    pub nib: Nib,
    pub form: Form,
    pub rgb: u32,
    hsv: [f32; 3],
    pub own: bool,
    pub drop: bool,
    pub mirror: bool,
    /// Her fırçanın kendi kalınlığı ve koyuluğu (0–1).
    size: [f32; 7],
    flow: [f32; 7],
    /// Titreme giderme (0–1).
    calm: f32,
    layer: u32,
    /// Son fırça; silgiden `X` ile dönülür.
    before: Nib,
    live: Vec<Stroke>,
    from: (f32, f32),
    calmed: (f32, f32),
    seen: (f32, f32),
    /// Kalem dokunurken: basınç ve arkasındaki silgi.
    pub pen: Option<(f32, bool)>,
    canvas: Option<(CKey, Canvas)>,
    tiles: HashMap<(i32, i32), (ID2D1Bitmap1, [i32; 4])>,
}
impl Default for Draw {
    fn default() -> Draw {
        Draw {
            nib: Nib::Pen, form: Form::Free, rgb: INKS[0], hsv: to_hsv(INKS[0]), own: false, drop: false, mirror: false,
            size: [0.22, 0.12, 0.3, 0.45, 0.6, 0.2, 0.45], flow: [1.0, 0.9, 1.0, 0.4, 0.5, 1.0, 1.0], calm: 0.25,
            layer: 0, before: Nib::Pen, live: vec![], from: (0.0, 0.0), calmed: (0.0, 0.0), seen: (0.0, 0.0), pen: None, canvas: None, tiles: HashMap::new(),
        }
    }
}
impl Draw {
    fn i(&self) -> usize {
        Nib::ALL.iter().position(|n| *n == self.nib).unwrap_or(0)
    }
    /// Kaydırıcının yerinden çapa: uzun kenarın binde 0,6'sından binde 90'ına.
    fn wide(t: f32) -> f32 {
        0.6 + 90.0 * t * t
    }
    /// Süren çizgiyi bırakır.
    pub fn drop_live(&mut self) {
        self.live.clear();
        if let Some((_, c)) = &mut self.canvas {
            c.live(0, None);
            c.live(1, None);
        }
    }
    /// Ekran kartı değiştiğinde ya da fotoğraf kapandığında.
    pub fn forget(&mut self) {
        (self.canvas, self.live) = (None, vec![]);
        self.tiles.clear();
    }
}

impl App {
    /// Çizim bölümü açık ve fotoğrafa çizilebilir mi?
    pub fn drawing(&self) -> bool {
        self.panel == Some(Tab::Draw) && self.screen == Screen::View && !self.video && self.crop.is_none() && self.cmp.is_none() && self.cur().is_some()
    }
    /// Çizilecek katman; seçili katman yoksa en üstteki.
    fn layer_at(&self) -> Option<usize> {
        let v = &self.look.paint.layers;
        v.iter().position(|l| l.id == self.dr.layer).or(v.len().checked_sub(1))
    }
    fn stroke(&self, pts: Vec<(f32, f32, f32)>, sharp: bool) -> Stroke {
        let d = &self.dr;
        let nib = if d.pen.is_some_and(|p| p.1) { Nib::Erase } else { d.nib };
        let i = Nib::ALL.iter().position(|n| *n == nib).unwrap_or(0);
        Stroke { nib, rgb: d.rgb, size: Draw::wide(d.size[i]), alpha: d.flow[i].max(0.02), pts, sharp }
    }
    fn set_live(&mut self, s: Stroke) {
        let twin = self.dr.mirror.then(|| { let mut t = s.clone(); t.pts.iter_mut().for_each(|p| p.0 = 1.0 - p.0); t });
        self.dr.live = std::iter::once(s).chain(twin).collect();
        let Some(id) = self.layer_at().map(|i| self.look.paint.layers[i].id) else { return };
        if let Some((_, c)) = &mut self.dr.canvas {
            for i in 0..2 {
                c.live(i, self.dr.live.get(i).map(|s| (id, s)));
            }
        }
    }
    pub fn draw_down(&mut self, x: f32, y: f32) -> bool {
        // Ctrl ile sürüklemek fotoğrafı kaydırır.
        if !self.drawing() || self.mods.0 {
            return false;
        }
        if self.dr.drop {
            if let Some((_, c)) = self.pixel() {
                self.set_ink((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
                self.dr.drop = false;
            }
            return true;
        }
        let Some(p) = self.to_photo(x, y).filter(|p| (0.0..=1.0).contains(&p.0) && (0.0..=1.0).contains(&p.1)) else { return false };
        if self.look.paint.layers.is_empty() {
            // Boş katman geri alma adımı sayılmaz; çizgiyle birlikte gelir.
            self.dr.layer = 1;
        } else if self.layer_at().is_some_and(|i| self.look.paint.layers[i].hide) {
            self.oops(tr("Seçili katman gizli. Çizmek için katmanı gösterin ya da başka katman seçin.", "The selected layer is hidden. Show it or select another layer to draw."));
            return true;
        }
        self.sync_canvas();
        (self.dr.from, self.dr.calmed, self.dr.seen) = (p, (x, y), (x, y));
        let q = self.dr.pen.map_or(REST, |q| q.0);
        let s = if self.dr.form == Form::Free { self.stroke(vec![(p.0, p.1, q)], false) } else { self.stroke(outline(self.dr.form, p, p, 1.0, false), true) };
        self.set_live(s);
        true
    }
    pub fn draw_drag(&mut self, end: bool) {
        let Some(first) = self.dr.live.first() else { return };
        let (x, y) = self.mouse;
        if self.dr.form != Form::Free {
            let (Some(p), Some(n)) = (self.to_photo(x, y), self.whole()) else { return };
            let s = self.stroke(outline(self.dr.form, self.dr.from, p, n.0 / n.1, self.mods.1), true);
            return self.set_live(s);
        }
        let k = if end { 1.0 } else { 1.0 - self.dr.calm * 0.88 };
        let c = self.dr.calmed;
        let c = (c.0 + (x - c.0) * k, c.1 + (y - c.1) * k);
        self.dr.calmed = c;
        if (c.0 - self.dr.seen.0).hypot(c.1 - self.dr.seen.1) < 0.7 {
            return;
        }
        let Some(p) = self.to_photo(c.0, c.1) else { return };
        let mut s = first.clone();
        // Bırakırken basınç sıfıra düşer; son ölçü korunur.
        let last = s.pts.last().map_or(REST, |q| q.2);
        let q = if end { last } else { self.dr.pen.map_or(REST, |q| last + (q.0 - last) * 0.6) };
        s.pts.push((p.0, p.1, q));
        self.dr.seen = c;
        self.set_live(s);
    }
    pub fn draw_up(&mut self) {
        self.draw_drag(true);
        let v = std::mem::take(&mut self.dr.live);
        self.dr.drop_live();
        let moved = |s: &Stroke| s.pts.iter().any(|p| (p.0 - s.pts[0].0).abs() + (p.1 - s.pts[0].1).abs() > 0.002);
        // Şekil aracında yanlışlıkla tıklama iz bırakmaz; serbest çizimde nokta bırakır.
        if v.is_empty() || v[0].sharp && !moved(&v[0]) {
            return;
        }
        self.commit(v);
    }
    fn commit(&mut self, v: Vec<Stroke>) {
        self.snap(0);
        let i = match self.layer_at() {
            Some(i) => i,
            None => {
                self.dr.layer = self.look.paint.add().unwrap_or(1);
                0
            }
        };
        self.dr.layer = self.look.paint.layers[i].id;
        self.look.paint.layers[i].strokes.extend(v.into_iter().map(Arc::new));
    }
    fn set_ink(&mut self, c: u32) {
        (self.dr.rgb, self.dr.hsv) = (c, to_hsv(c));
        if self.dr.nib == Nib::Erase {
            self.dr.nib = self.dr.before;
        }
    }
    pub fn draw_act(&mut self, d: Dr) {
        self.dr.drop_live();
        match d {
            Dr::Nib(n) => {
                if n == Nib::Erase && self.dr.nib != Nib::Erase {
                    self.dr.before = self.dr.nib;
                }
                self.dr.nib = n;
            }
            Dr::Form(f) => self.dr.form = f,
            Dr::Color(i) => self.set_ink(INKS[i as usize % 24]),
            Dr::Drop => self.dr.drop = !self.dr.drop,
            Dr::Own => self.dr.own = !self.dr.own,
            Dr::Mirror => self.dr.mirror = !self.dr.mirror,
            Dr::Add => {
                let (Some(n), f) = (self.whole(), if self.dr.form == Form::Free { Form::Line } else { self.dr.form }) else { return };
                let (a, z) = (self.area(), self.area().w.min(self.area().h) * 0.15);
                let (Some(p), Some(q)) = (self.to_photo(a.cx() - z, a.cy() - z * 0.6), self.to_photo(a.cx() + z, a.cy() + z * 0.6)) else { return };
                let s = self.stroke(outline(f, p, q, n.0 / n.1, false), true);
                self.commit(vec![s]);
            }
            Dr::LayerAdd => {
                if self.look.paint.layers.len() >= MAX_LAYERS {
                    return self.oops(trf!("En çok {MAX_LAYERS} katman olabilir", "There can be at most {MAX_LAYERS} layers"));
                }
                self.snap(0);
                self.dr.layer = self.look.paint.add().unwrap_or(0);
            }
            Dr::LayerSel(id) => self.dr.layer = id,
            Dr::LayerHide(id) => {
                self.snap(0);
                if let Some(l) = self.look.paint.layers.iter_mut().find(|l| l.id == id) {
                    l.hide = !l.hide;
                }
            }
            Dr::LayerMove(up) => {
                let Some(i) = self.layer_at() else { return };
                let j = if up { i + 1 } else { i.wrapping_sub(1) };
                if j < self.look.paint.layers.len() {
                    self.snap(0);
                    self.look.paint.layers.swap(i, j);
                }
            }
            Dr::LayerDel => {
                if let Some(i) = self.layer_at() {
                    self.snap(0);
                    self.look.paint.layers.remove(i);
                    self.dr.layer = 0;
                }
            }
        }
    }
    pub fn draw_get(&self, s: Sl) -> (f32, String) {
        let (d, i) = (&self.dr, self.dr.i());
        let pct = |v: f32| trf!("%{:.0}", "{:.0}%", v * 100.0);
        match s {
            Sl::DrawSize => (d.size[i], crate::util::fmt_num(Draw::wide(d.size[i]) as f64, 1)),
            Sl::DrawFlow => (d.flow[i], pct(d.flow[i])),
            Sl::DrawCalm => (d.calm, pct(d.calm)),
            Sl::DrawInk(k) => (d.hsv[k as usize % 3], if k == 0 { format!("{:.0}°", d.hsv[0] * 360.0) } else { pct(d.hsv[k as usize % 3]) }),
            Sl::LayerFlow => self.layer_at().map_or((1.0, String::new()), |i| { let v = self.look.paint.layers[i].alpha; (v, pct(v)) }),
            _ => (0.0, String::new()),
        }
    }
    pub fn draw_default(s: Sl) -> f32 {
        match s {
            Sl::DrawSize | Sl::DrawCalm => 0.25,
            _ => 1.0,
        }
    }
    pub fn draw_slide(&mut self, s: Sl, t: f32) {
        let i = self.dr.i();
        match s {
            Sl::DrawSize => self.dr.size[i] = t,
            Sl::DrawFlow => self.dr.flow[i] = t,
            Sl::DrawCalm => self.dr.calm = t,
            Sl::DrawInk(k) => {
                self.dr.hsv[k as usize % 3] = t;
                self.dr.rgb = from_hsv(self.dr.hsv);
            }
            Sl::LayerFlow => {
                if let Some(i) = self.layer_at() {
                    self.look.paint.layers[i].alpha = t;
                }
            }
            _ => {}
        }
    }
    /// Çizim bölümünün kısayolları.
    pub fn draw_key(&mut self, vk: u16) -> bool {
        if !self.drawing() {
            return false;
        }
        match vk {
            0x1B if !self.dr.live.is_empty() => {
                self.dr.drop_live();
                self.drag = Drag::None;
            }
            0x1B if self.dr.drop => self.dr.drop = false,
            // [ ve ]
            0xDB | 0xDD => {
                let i = self.dr.i();
                self.dr.size[i] = (self.dr.size[i] + if vk == 0xDB { -0.04 } else { 0.04 }).clamp(0.0, 1.0);
                self.say(trf!("Kalınlık: {}", "Thickness: {}", self.draw_get(Sl::DrawSize).1));
            }
            0x58 => {
                let n = if self.dr.nib == Nib::Erase { self.dr.before } else { Nib::Erase };
                self.draw_act(Dr::Nib(n));
                self.say(n.label());
            }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------ ekran
    fn sync_canvas(&mut self) {
        let (Some(k), Some(n)) = (self.ckey(), self.whole()) else { return };
        if self.dr.canvas.as_ref().map(|c| &c.0) != Some(&k) {
            self.dr.forget();
            self.dr.canvas = Some((k, Canvas::new(n)));
        }
        // İlk çizgi, daha geri alma kaydına girmemiş boş bir katmanda görünür.
        let mut p = self.look.paint.clone();
        if p.layers.is_empty() {
            p.add();
        }
        if let Some((_, c)) = &mut self.dr.canvas {
            c.sync(&p);
        }
    }
    /// Çizimi fotoğrafın üstüne koyar.
    pub fn paint_drawing(&mut self) {
        if self.look.paint.layers.is_empty() && self.dr.live.is_empty() {
            return self.dr.forget();
        }
        self.sync_canvas();
        // Boş katmandaki ilk çizgi, katman henüz yokken de sürer.
        if self.look.paint.layers.is_empty() {
            let v = self.dr.live.clone();
            if let Some((_, c)) = &mut self.dr.canvas {
                v.iter().enumerate().for_each(|(i, s)| c.live(i, Some((1, s))));
            }
        }
        let Some((map, _)) = self.placing().map(|(f, u)| (Map::of(f), u)) else { return };
        let Some((_, c)) = &mut self.dr.canvas else { return };
        for (t, at, px) in c.flush() {
            match px.and_then(|px| self.g.tile(&px, (at[2] - at[0]) as u32, (at[3] - at[1]) as u32)) {
                Some(b) => self.dr.tiles.insert(t, (b, at)),
                None => self.dr.tiles.remove(&t),
            };
        }
        let (w, h) = (c.w as f32, c.h as f32);
        let m = Matrix3x2 { M11: map.x.0 / w, M12: map.x.1 / w, M21: map.y.0 / h, M22: map.y.1 / h, M31: map.o.0, M32: map.o.1 };
        // Kırpılmış fotoğrafta çizim kenardan taşmaz.
        let clip = self.crop.is_none().then(|| self.dims()).flatten().map(|d| { let ((x, y), z) = (self.to_screen(0.0, 0.0), self.v.z / self.g.scale); r(x, y, d.0 * z, d.1 * z) });
        if let Some(a) = clip {
            self.g.clip(a);
        }
        self.g.draw_tiles(self.dr.tiles.values().map(|t| (&t.0, r(t.1[0] as f32, t.1[1] as f32, (t.1[2] - t.1[0]) as f32, (t.1[3] - t.1[1]) as f32))), m);
        if clip.is_some() {
            self.g.unclip();
        }
    }
    /// Fırçanın boyunu gösteren halka ve renk alma imleci.
    pub fn paint_nib(&mut self) {
        let over = self.inside && self.hit(self.mouse).is_some_and(|h| h.act == Act::Canvas);
        if !self.drawing() || !over {
            return;
        }
        let (x, y) = self.mouse;
        if self.dr.drop {
            if let Some((_, c)) = self.pixel() {
                self.g.circle(x + 22.0, y - 22.0, 15.0, WHITE);
                self.g.circle(x + 22.0, y - 22.0, 13.0, C::hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32));
            }
            return;
        }
        let Some(u) = self.placing().map(|p| p.1) else { return };
        let q = (Draw::wide(self.dr.size[self.dr.i()]) * 0.5 * u).max(1.5);
        self.g.ring(r(x - q, y - q, q * 2.0, q * 2.0), q, BLACK.a(0.55), 2.2);
        self.g.ring(r(x - q, y - q, q * 2.0, q * 2.0), q, WHITE, 1.0);
    }
    pub fn draw_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.undo_row(x, y + 2.0, w);
        y = self.p_title(x, y - 6.0, w, tr("Fırça", "Brush"));
        let nib = self.dr.nib;
        let v: Vec<Btn> = Nib::ALL.iter().map(|n| bo(n.label(), Act::Dr(Dr::Nib(*n)), nib == *n)).collect();
        y = self.p_btns(x, y, w, &v);
        y = self.p_slider(x, y, w, tr("Kalınlık", "Thickness"), Sl::DrawSize);
        y = self.p_slider(x, y, w, if nib == Nib::Erase { tr("Silme gücü", "Strength") } else { tr("Koyuluk", "Opacity") }, Sl::DrawFlow);
        if nib != Nib::Erase {
            y = self.p_title(x, y, w, tr("Renk", "Color"));
            let s = w / 8.0;
            for (i, c) in INKS.iter().enumerate() {
                let a = r(x + s * (i % 8) as f32, y + 32.0 * (i / 8) as f32, s, 32.0);
                let act = Act::Dr(Dr::Color(i as u8));
                let q = 10.5 + self.hov(a, &act).min(1.0);
                self.g.circle(a.cx(), a.cy(), q, C::hex(*c));
                let (l, t) = (self.g.theme.line, self.g.theme.accent);
                self.g.ring(r(a.cx() - q, a.cy() - q, q * 2.0, q * 2.0), q, l.a(0.35), 1.0);
                if self.dr.rgb == *c {
                    self.g.ring(r(a.cx() - 14.0, a.cy() - 14.0, 28.0, 28.0), 14.0, t, 2.2);
                }
                self.hot(a, act, &ink_name(i));
                self.hot_on(false, self.dr.rgb == *c);
            }
            y += 102.0;
            y = self.p_btns(x, y, w, &[bo(tr("Fotoğraftan al", "Pick from photo"), Act::Dr(Dr::Drop), self.dr.drop), bo(tr("Kendi rengim", "Custom color"), Act::Dr(Dr::Own), self.dr.own)]);
            if self.dr.own {
                let c = C::hex(self.dr.rgb);
                self.g.round(r(x, y, w, 26.0), 8.0, c);
                y += 34.0;
                y = self.p_slider(x, y, w, tr("Renk tonu", "Hue"), Sl::DrawInk(0));
                y = self.p_slider(x, y, w, tr("Doygunluk", "Saturation"), Sl::DrawInk(1));
                y = self.p_slider(x, y, w, tr("Parlaklık", "Brightness"), Sl::DrawInk(2));
            }
        }
        y = self.p_title(x, y, w, tr("Biçim", "Shape"));
        let f = self.dr.form;
        let v: Vec<Btn> = Form::ALL.iter().map(|q| bo(q.label(), Act::Dr(Dr::Form(*q)), f == *q)).collect();
        y = self.p_btns(x, y, w, &v);
        if f == Form::Free {
            y = self.p_slider(x, y, w, tr("Titreme giderme", "Stabilizer"), Sl::DrawCalm);
        } else {
            y = self.p_note(x, y, w, tr("Shift: kare, daire ya da 45 derecelik çizgi.", "Shift: square, circle or 45-degree line."));
            y = self.p_btns(x, y, w, &[b(tr("Ortaya koy", "Place in the center"), Act::Dr(Dr::Add))]);
        }
        y = self.p_toggle(x, y, w, tr("Aynalı çizim", "Mirror drawing"), self.dr.mirror, Act::Dr(Dr::Mirror));
        y = self.p_title(x, y, w, tr("Katmanlar", "Layers"));
        let cur = self.layer_at();
        let v: Vec<(usize, u32, bool, usize)> = self.look.paint.layers.iter().enumerate().map(|(i, l)| (i, l.id, l.hide, l.strokes.len())).rev().collect();
        for (i, id, hide, n) in v {
            let l = trf!("Katman {id}  ·  {n} çizgi", "Layer {id}  ·  {n} strokes");
            self.tbtn(r(x, y, w - 84.0, 30.0), &l, Act::Dr(Dr::LayerSel(id)), cur == Some(i), false);
            self.hot_on(false, cur == Some(i));
            self.tbtn(r(x + w - 78.0, y, 78.0, 30.0), if hide { tr("Göster", "Show") } else { tr("Gizle", "Hide") }, Act::Dr(Dr::LayerHide(id)), hide, false);
            y += 34.0;
        }
        let mut v = vec![b(tr("Katman ekle", "Add layer"), Act::Dr(Dr::LayerAdd))];
        if cur.is_some() {
            v.push(b(tr("Yukarı", "Up"), Act::Dr(Dr::LayerMove(true))));
            v.push(b(tr("Aşağı", "Down"), Act::Dr(Dr::LayerMove(false))));
            v.push(b(tr("Katmanı sil", "Delete layer"), Act::Dr(Dr::LayerDel)));
        }
        y = self.p_btns(x, y + 2.0, w, &v);
        if cur.is_some() {
            y = self.p_slider(x, y, w, tr("Katmanın koyuluğu", "Layer opacity"), Sl::LayerFlow);
        }
        y = self.p_note(x, y, w, tr("[ ve ] kalınlık, X silgi. Ctrl ile sürüklemek fotoğrafı kaydırır, tekerlek yakınlaştırır. Basınçlı kalem ve arkasındaki silgi tanınır.", "[ and ] thickness, X eraser. Ctrl+drag moves the photo, the wheel zooms. Pressure pens and their eraser end are recognized."));
        self.tbtn(r(x, y + 4.0, w, 34.0), tr("Kopyasını kaydet…", "Save a copy…"), Act::Export, false, true);
        self.p_note(x, y + 48.0, w, tr("Özgün dosya değişmez, çizim yeni bir kopyaya basılır.", "The original stays unchanged; the drawing goes into a new copy."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_survive_the_round_trip() {
        for c in INKS {
            assert_eq!(from_hsv(to_hsv(c)), c, "{c:06x}");
        }
    }
    #[test]
    fn shift_makes_even_shapes() {
        let v = outline(Form::Rect, (0.1, 0.1), (0.5, 0.2), 2.0, true);
        let (w, h) = ((v[2].0 - v[0].0) * 2.0, v[2].1 - v[0].1);
        assert!((w - h).abs() < 1e-5 && (w - 0.8).abs() < 1e-5);
        let v = outline(Form::Line, (0.5, 0.5), (0.9, 0.53), 1.0, true);
        assert!((v[1].1 - 0.5).abs() < 1e-5);
    }
}
