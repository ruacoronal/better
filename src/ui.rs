//! Görüntüleyici arayüzü. Her karede yeniden çizilir; yalnızca bir şey değişince kare üretilir.
use crate::app::*;
use crate::export::Fmt;
use crate::formats::Kind;
use crate::gfx::*;
use crate::icons;
use crate::items::Sort;
use crate::loader::*;
use crate::mpv::Conv;
pub use crate::player::RENDER;
use crate::player::{fmt_rate, COLORS, FONTS, PAGES};
use crate::util::*;
use std::time::{Duration, Instant};

pub fn ease(cur: &mut f32, to: f32, dt: f32, speed: f32) -> bool {
    if (*cur - to).abs() < 0.004 {
        *cur = to;
        return false;
    }
    *cur += (to - *cur) * (1.0 - (-dt * speed).exp());
    true
}
pub struct MI {
    pub icon: &'static str,
    pub label: String,
    pub key: &'static str,
    pub act: Act,
    pub on: bool,
}
fn mi(icon: &'static str, label: impl Into<String>, key: &'static str, act: Act) -> MI {
    MI { icon, label: label.into(), key, act, on: false }
}
fn mon(label: impl Into<String>, act: Act, on: bool) -> MI {
    MI { icon: if on { icons::CHECK } else { "" }, label: label.into(), key: "", act, on }
}
fn sep() -> MI {
    mi("", "", "", Act::Block)
}
const T: Ts = Ts::new(13.0, 400);
const TS: Ts = Ts::new(12.0, 400);
const TB: Ts = Ts::new(13.0, 600);
/// Belge sayfasının küçük resim anahtarı.
fn page_key(p: &std::path::Path, n: u32) -> String {
    format!("?{n}?{}", p.to_string_lossy())
}
pub type Btn = (String, Act, bool);
pub fn b(l: impl Into<String>, a: Act) -> Btn {
    (l.into(), a, false)
}
pub fn bo(l: impl Into<String>, a: Act, on: bool) -> Btn {
    (l.into(), a, on)
}

/// Programın kendi simgesi (küçük resim anahtarı).
pub const LOGO: &str = "better:logo";
impl App {
    pub fn paint(&mut self, dt: f32, vsync: bool) -> windows::core::Result<()> {
        self.dt = dt.min(0.05);
        self.busy = false;
        self.hot.clear();
        self.want.clear();
        let view = self.screen == Screen::View;
        // Video her zaman koyu; geri kalanı seçilen temayı izler.
        let base = view && (self.video || self.full) || self.dark();
        if self.g.theme.dark != base {
            self.g.set_dark(base);
        }
        if self.advance() {
            self.busy = true;
        }
        let d = self.dt;
        if ease(&mut self.panel_a, if self.panel.is_some() && view { 1.0 } else { 0.0 }, d, 22.0) {
            self.busy = true;
            self.v.snap_if_fit();
        }
        // Tam ekranda ve videoda denetimler hareketsizlikte gizlenir.
        let idle = self.moved.elapsed() > Duration::from_millis(2200);
        let over = self.hit(self.mouse).is_some_and(|h| !matches!(h.act, Act::Canvas | Act::Caption)) && self.inside;
        let hold = self.panel.is_some() || self.menu.is_some() || self.drag != Drag::None || self.crop.is_some() || self.picking || self.toast.as_ref().is_some_and(|t| t.bad);
        let paused = self.video && !self.full && (self.p.flag("pause") || !self.shown || !self.p.has_picture());
        let auto = view && (self.full || self.video);
        let vis = !auto || hold || paused || !idle && self.inside || over && !idle;
        if ease(&mut self.chrome, vis as u8 as f32, d, if vis { 26.0 } else { 11.0 }) {
            self.busy = true;
        }
        match self.screen {
            Screen::View => self.paint_view(),
            Screen::Home => self.paint_home(),
            Screen::Browse => self.paint_browse(),
        }
        self.window_buttons(self.screen == Screen::View);
        self.overlays();
        let r = self.g.end(vsync);
        self.fetch_thumbs();
        // İçerik imlecin altından kaydıysa üzerine gelme durumu tazelenir.
        if self.inside && self.drag == Drag::None && self.moved.elapsed() < Duration::from_secs(4) {
            let m = self.mouse;
            let hv = self.hit(m).map(|h| h.act.clone()).filter(|a| !matches!(a, Act::Block | Act::Canvas | Act::Caption));
            if hv != self.hover {
                self.hover = hv;
                self.hover_at = Instant::now();
                self.busy = true;
            }
        }
        if self.fx.len() > 3000 {
            self.fx.retain(|_, v| *v > 0.0);
        }
        r
    }
    // ---------------------------------------------------------------- temel öğeler
    pub fn hot(&mut self, r: R, act: Act, tip: &str) {
        self.hot.push(Hot { r, act, tip: tip.into() });
    }
    /// Yumuşak üzerine gelme değeri.
    pub fn hov(&mut self, a: R, act: &Act) -> f32 {
        let id = hash(act);
        let to = if self.inside && a.has(self.mouse) && self.hover.as_ref() == Some(act) { if self.press.as_ref() == Some(act) { 1.6 } else { 1.0 } } else { 0.0 };
        let dt = self.dt;
        let v = self.fx.entry(id).or_insert(0.0);
        if ease(v, to, dt, 24.0) {
            self.busy = true;
        }
        *v
    }
    pub fn ibtn(&mut self, a: R, icon: &str, act: Act, tip: &str, on: bool, k: f32) {
        let h = self.hov(a, &act);
        let t = &self.g.theme;
        let (fill, col) = (t.fill.fade(h * 1.3), if on { t.accent } else { t.text });
        let base = if on { t.accent.a(0.16) } else { C(0.0, 0.0, 0.0, 0.0) };
        if on {
            self.g.round(a, 8.0, base.fade(k));
        }
        self.g.round(a, 8.0, fill.fade(k));
        let big = [icons::PLAY, icons::PAUSE, icons::PREV, icons::NEXT].contains(&icon);
        if icon == icons::GO_BACK && act == Act::Skip(-10) || act == Act::Skip(30) {
            self.g.text(icon, a, Ts::icon(23.0), col.fade(k));
            self.g.text(if icon == icons::GO_BACK { "10" } else { "30" }, r(a.x, a.y + 1.0, a.w, a.h), Ts::new(7.5, 700).c(), col.fade(k));
        } else {
            self.g.text(icon, a, if big { Ts::fill(if a.h > 38.0 { 24.0 } else { 18.0 }) } else { Ts::icon(18.0) }, col.fade(k));
        }
        if k > 0.4 {
            self.hot(a, act, tip);
        }
    }
    pub fn tbtn(&mut self, a: R, label: &str, act: Act, on: bool, strong: bool) {
        let h = self.hov(a, &act);
        let t = &self.g.theme;
        let (bg, fg) = if strong { (t.accent.mix(WHITE, h * 0.10), WHITE) } else if on { (t.accent.a(if t.dark { 0.30 } else { 0.18 }), if t.dark { WHITE } else { t.accent }) } else { (t.fill.mix(t.fill2, h.min(1.0)), t.text) };
        self.g.round(a, 8.0, bg);
        self.g.text(label, a.inset(4.0), Ts::new(12.5, if strong || on { 600 } else { 500 }).c(), fg);
        self.hot(a, act, "");
    }
    pub fn seg(&mut self, a: R, v: &[Btn]) {
        let t = self.g.theme.fill;
        self.g.round(a, 9.0, t);
        let w = (a.w - 4.0) / v.len() as f32;
        for (i, (l, act, on)) in v.iter().enumerate() {
            let c = r(a.x + 2.0 + w * i as f32, a.y + 2.0, w, a.h - 4.0);
            if *on {
                self.g.shadow(c, 7.0, 3.0, 0.16);
                let f = if self.g.theme.dark { C::hex(0x5e5e63) } else { WHITE };
                self.g.round(c, 7.0, f);
            }
            let col = if *on { self.g.theme.text } else { self.g.theme.dim };
            self.g.text(l, c, Ts::new(12.5, if *on { 600 } else { 500 }).c(), col);
            self.hot(c, act.clone(), "");
        }
    }
    fn track(&mut self, a: R, s: Sl, t: f32, fill_from: f32, thick: f32, k: f32) {
        let h = self.hov(a, &Act::Slide(s)).min(1.0);
        let drag = matches!(self.drag, Drag::Slide(x, _) if x == s);
        let th = thick + h * 1.5;
        let bar = r(a.x, a.cy() - th / 2.0, a.w, th);
        let (f2, ac) = (self.g.theme.fill2, self.g.theme.accent);
        self.g.round(bar, th / 2.0, f2.fade(k));
        let (x0, x1) = (a.x + a.w * fill_from.min(t), a.x + a.w * fill_from.max(t));
        if x1 > x0 {
            self.g.round(r(x0, bar.y, x1 - x0, th), th / 2.0, ac.fade(k));
        }
        let rad = if s == Sl::Seek { 5.0 * h.max(drag as u8 as f32) + 1.5 } else { 7.0 };
        let x = a.x + a.w * t.clamp(0.0, 1.0);
        self.g.circle(x, a.cy() + 0.8, rad + 0.8, BLACK.a(0.22 * k));
        self.g.circle(x, a.cy(), rad, WHITE.a(k));
        self.hot(a, Act::Slide(s), "");
    }

    // ---------------------------------------------------------------- görüntüleyici
    fn paint_view(&mut self) {
        let (w, h) = self.g.size();
        let full = r(0.0, 0.0, w, h);
        let pic = self.video && self.shown && self.p.has_picture();
        let bg = if pic { None } else if self.video || self.full { Some(BLACK) } else { Some(self.g.theme.canvas) };
        // Yalnız ses: düz siyah yerine şarkı adından türeyen yumuşak bir renk geçişi.
        let tune = self.video && self.shown && !pic && !self.p.has_video();
        self.g.soft = tune;
        self.g.begin_scene(bg);
        if tune {
            const HUES: [(u32, u32); 5] = [(0x7a3cff, 0xff4d8d), (0x1f6bff, 0x19c7b5), (0xff7a3c, 0xc42bd1), (0x12a874, 0x2b5bd1), (0xff3d6e, 0x5b2bd1)];
            let q = HUES[hash(&self.p.key) as usize % HUES.len()];
            self.g.fade_v(full, C::hex(q.0), C::hex(q.1));
            self.g.circle(w * 0.8, h * 0.2, h * 0.32, C::hex(q.1));
            self.g.circle(w * 0.15, h * 0.85, h * 0.36, C::hex(q.0));
        }
        if !self.video {
            self.paint_image();
        }
        self.g.begin_ui();
        self.g.soft = false;
        if tune {
            self.g.rect(full, BLACK.a(0.42));
        }
        self.hot(full, Act::Canvas, "");
        if self.video {
            // Denetimler görünürken altyazı çubuğun üstüne çıkar.
            let user = self.st.num("altyazi_konum", 95.0);
            let to = if self.chrome > 0.5 { user.min(((h - 122.0) / h * 100.0) as f64) } else { user }.round() as i64;
            if to != self.p.sub_pos && self.p.mpv.is_some() {
                self.p.sub_pos = to;
                self.p.set("sub-pos", &to.to_string());
            }
            self.video_state(pic);
        } else {
            self.image_state();
        }
        let k = self.chrome;
        if let Some(c) = &self.crop {
            let c = c.r;
            self.paint_crop(c);
        }
        if k > 0.0 {
            self.toolbar(k);
            if self.crop.is_some() {
                self.crop_bar();
            } else if self.video {
                self.hud(k);
            } else {
                self.filmstrip(k);
                self.anim_bar(k);
                self.save_pill();
            }
        }
        self.panel(k);
        if self.picking {
            self.loupe();
        }
    }
    fn paint_image(&mut self) {
        let shown = self.shown_img().map(|i| (i.w as f32, i.h as f32, i.opaque));
        if let Some((tw, th, opaque)) = shown {
            let Some(m) = self.img_matrix(tw, th) else { return };
            let (dw, dh) = self.dims().unwrap();
            let (x0, y0) = self.to_screen(0.0, 0.0);
            let k = self.v.z / self.g.scale;
            let a = r(x0, y0, dw * k, dh * k);
            if !self.full && self.v.fit && self.g.theme.dark {
                self.g.shadow(a, 0.0, 14.0, 0.25);
            } else if !self.full && self.v.fit {
                self.g.shadow(a, 0.0, 12.0, 0.12);
            }
            if !opaque {
                match self.st.num("zemin", 0.0) as u8 {
                    1 => self.g.rect(a, WHITE),
                    2 => self.g.rect(a, BLACK),
                    3 => {}
                    _ => self.g.checker(a),
                }
            }
            let cm = (!self.adj.is_zero()).then(|| self.adj.matrix());
            let nat = self.cur().unwrap().info.nat.0 as f32;
            // Yeterince yaklaşınca pikseller net kareler olarak görünür.
            let sharp = self.v.z >= 3.0 && !self.kind().vector() && tw >= nat * 0.99;
            self.g.draw_img(self.shown_img().unwrap(), m, 1.0, sharp, cm.as_ref());
            if self.v.z >= 14.0 && sharp {
                self.pixel_grid(a, k);
            }
        } else if let Some(Thumb::Ok(i, _)) = self.item().and_then(|i| self.thumbs.get(&if self.doc() { page_key(&i.path, self.page) } else { i.path.to_string_lossy().into_owned() })) {
            // Asıl görüntü gelene kadar küçük resmi büyüterek göster.
            let a = self.area();
            self.g.contain(i, a, 0.0, 1.0);
        }
    }
    fn pixel_grid(&mut self, a: R, k: f32) {
        let (w, h) = self.g.size();
        let c = C(0.5, 0.5, 0.5, 0.28);
        let mut x = a.x + ((-a.x).max(0.0) / k).floor() * k;
        while x < a.right().min(w) {
            self.g.line(x, a.y.max(0.0), x, a.bottom().min(h), c, 0.5);
            x += k;
        }
        let mut y = a.y + ((-a.y).max(0.0) / k).floor() * k;
        while y < a.bottom().min(h) {
            self.g.line(a.x.max(0.0), y, a.right().min(w), y, c, 0.5);
            y += k;
        }
    }
    fn image_state(&mut self) {
        let a = self.area();
        if self.cur().is_some() {
            return;
        }
        if let Some(e) = self.entry().and_then(|e| e.err.clone()) {
            let (t, d) = (self.g.theme.text, self.g.theme.dim);
            self.g.text(icons::WARN, r(a.x, a.cy() - 92.0, a.w, 50.0), Ts::icon(38.0), d);
            self.g.text("Bu dosya gösterilemiyor", r(a.x, a.cy() - 34.0, a.w, 28.0), Ts::new(18.0, 600).c(), t);
            self.g.text(&e, r(a.cx() - 220.0, a.cy() - 2.0, 440.0, 48.0), T.c().wrap(), d);
            if crate::pdf::locked(&e) {
                self.tbtn(r(a.cx() - 90.0, a.cy() + 54.0, 180.0, 32.0), "Parolayı gir…", Act::Tool(Tool::Unlock), false, true);
                return;
            }
            self.tbtn(r(a.cx() - 90.0, a.cy() + 54.0, 180.0, 32.0), "Başka uygulamayla aç", Act::Tool(Tool::OpenWith), false, true);
        } else if self.buffering.elapsed().as_millis() > 0 {
            self.spinner(a.cx(), a.cy(), 13.0);
        }
    }
    pub fn spinner(&mut self, x: f32, y: f32, rad: f32) {
        self.busy = true;
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f32 / 1000.0;
        let c = self.g.theme.text;
        for i in 0..10 {
            let a = i as f32 / 10.0 * std::f32::consts::TAU;
            let k = 1.0 - (t * 1.2 - i as f32 / 10.0).rem_euclid(1.0);
            let (s, q) = a.sin_cos();
            self.g.line(x + q * rad * 0.55, y + s * rad * 0.55, x + q * rad, y + s * rad, c.fade(0.12 + 0.75 * (1.0 - k)), rad * 0.17);
        }
    }

    // ---------------------------------------------------------------- araç çubuğu
    pub fn mac(&self) -> bool {
        self.st.num("dugme_solda", 0.0) > 0.0
    }
    /// Üst çubukta soldan ve sağdan pencere düğmelerine ayrılan pay.
    pub fn insets(&self) -> (f32, f32) {
        if self.mac() { (88.0, 12.0) } else { (12.0, 136.0) }
    }
    /// Araç kümesi: tek cam kapsülde yan yana ikonlar. Sol kenarını döndürür.
    pub fn capsule(&mut self, right: f32, v: Vec<(&'static str, Act, &'static str, bool)>, label: Option<(String, Act, &'static str)>, k: f32) -> f32 {
        let lw = label.as_ref().map_or(0.0, |l| self.g.measure(&l.0, Ts::new(12.0, 600), 200.0).0 + 20.0);
        let w = v.len() as f32 * 36.0 + lw + 8.0;
        let a = r(right - w, 7.0, w, 38.0);
        self.g.panel(a, 19.0, k, true);
        if k > 0.4 {
            self.hot(a, Act::Block, "");
        }
        let mut x = a.x + 4.0;
        if let Some((l, act, tip)) = label {
            let c = r(x + 2.0, a.y + 6.0, lw - 4.0, 26.0);
            let h = self.hov(c, &act);
            let t = &self.g.theme;
            let (f, tc) = (t.fill.mix(t.fill2, h.min(1.0)), t.text);
            self.g.round(c, 13.0, f.fade(k));
            self.g.text(&l, c, Ts::new(12.0, 600).c(), tc.fade(k));
            if k > 0.4 {
                self.hot(c, act, tip);
            }
            x += lw;
        }
        for (ic, act, tip, on) in v {
            self.ibtn(r(x + 1.0, a.y + 3.0, 34.0, 32.0), ic, act, tip, on, k);
            x += 36.0;
        }
        a.x
    }
    /// Sol üstteki logo: medya merkezine döner.
    pub fn logo_btn(&mut self, a: R, k: f32) {
        let h = self.hov(a, &Act::Home).min(1.0);
        let f = self.g.theme.fill2.fade(h * k);
        self.g.round(a, a.h / 2.0, f);
        self.thumb_key(LOGO, Kind::Unknown, r(a.cx() - 12.0, a.cy() - 12.0, 24.0, 24.0), 0.0, k, false);
        if k > 0.4 {
            self.hot(a, Act::Home, "Medya merkezi  Ctrl+H");
        }
    }
    fn toolbar(&mut self, k: f32) {
        let (w, _) = self.g.size();
        if k > 0.4 {
            self.hot(r(0.0, 0.0, w, TOP), Act::Caption, "");
        }
        let (li, ri) = self.insets();
        // sağ kapsül
        let mut v: Vec<(&'static str, Act, &'static str, bool)> = vec![(icons::GRID, Act::Browse, "Tümünü göster  G", false)];
        let p = self.panel;
        if self.video {
            v.push((icons::CC, Act::Menu(Menu::Subs), "Altyazı", false));
            v.push((icons::TUNE, Act::Panel(Tab::Picture), "Görüntü ve ses  E", p == Some(Tab::Picture)));
            v.push((icons::TOOLS, Act::Panel(Tab::Tools), "Video araçları  T", p == Some(Tab::Tools)));
        } else {
            v.push((icons::ROTATE, Act::Rot(1), "Döndür  R", false));
            v.push((icons::CROP, Act::Crop, "Kırp  C", self.crop.is_some()));
            v.push((icons::TUNE, Act::Panel(Tab::Edit), "Düzenle ve dışa aktar  E", p == Some(Tab::Edit)));
            v.push((icons::TOOLS, Act::Panel(Tab::Tools), "Bu türe özel araçlar  T", p == Some(Tab::Tools)));
            v.push((icons::TRASH, Act::Delete, "Çöp kutusuna taşı  Del", false));
        }
        v.push((icons::INFO, Act::Panel(Tab::Info), "Bilgi  I", p == Some(Tab::Info)));
        v.push((icons::MORE, Act::Menu(Menu::More), "Tüm komutlar", false));
        let room = (((w - li - ri - 230.0) / 36.0).max(2.0) as usize).min(v.len());
        let v = v.split_off(v.len() - room);
        let label = if w < 700.0 {
            None
        } else if self.video {
            let q = self.quality_badge();
            (!q.is_empty()).then_some((q, Act::Menu(Menu::Quality), "Kalite ve bit hızı"))
        } else if self.cur().is_some() {
            let fit = self.v.fit;
            Some((format!("%{:.0}", self.v.z / self.one() * 100.0), if fit { Act::Actual } else { Act::Fit }, if fit { "Gerçek boyut  1" } else { "Sığdır  0" }))
        } else {
            None
        };
        let rx = self.capsule(w - ri, v, label, k);
        // sol kapsül: ana sayfa, geri ve başlık
        let (title, sub) = self.titles();
        let back = self.from != Screen::View;
        let bw = 40.0 + if back { 36.0 } else { 0.0 };
        let tw = self.g.measure(&title, Ts::new(13.0, 600), 900.0).0.max(self.g.measure(&sub, Ts::new(11.0, 400), 900.0).0);
        let cw = (bw + tw + 22.0).min(rx - li - 12.0);
        let a = r(li, 7.0, cw, 38.0);
        self.g.panel(a, 19.0, k, true);
        self.logo_btn(r(a.x + 4.0, a.y + 3.0, 34.0, 32.0), k);
        if back {
            self.ibtn(r(a.x + 40.0, a.y + 3.0, 34.0, 32.0), icons::BACK, Act::Back, "Geri  Esc", false, k);
        }
        let (tc, dc) = (self.g.theme.text, self.g.theme.dim);
        let tr = r(a.x + bw + 4.0, a.y, (cw - bw - 16.0).max(0.0), 38.0);
        self.g.text(&title, r(tr.x, a.y + 4.0, tr.w, 17.0), Ts::new(13.0, 600), tc.fade(k));
        self.g.text(&sub, r(tr.x, a.y + 20.0, tr.w, 14.0), Ts::new(11.0, 400), dc.fade(k));
    }
    fn titles(&self) -> (String, String) {
        let Some(i) = self.item() else { return ("Better".into(), String::new()) };
        let mut s = vec![];
        if self.doc() {
            if self.pages() > 0 {
                s.push(format!("Sayfa {} / {}", self.page + 1, self.pages()));
            }
        } else if self.items.len() > 1 {
            s.push(format!("{} / {}", self.idx + 1, self.items.len()));
        }
        if self.video {
            if i.url {
                let t = self.p.str("media-title");
                if !t.is_empty() && t != i.title && !i.key().contains(t) {
                    s.push(t.to_string());
                }
                if !i.group.is_empty() {
                    s.push(i.group.clone());
                }
            }
            let (w, h) = (self.p.int("dwidth"), self.p.int("dheight"));
            if w > 0 && self.p.has_video() {
                s.push(format!("{w} × {h}"));
            }
        } else if let Some(c) = self.cur().filter(|_| !self.doc()) {
            s.push(format!("{} × {}", c.info.nat.0, c.info.nat.1));
        }
        if i.size > 0 {
            s.push(fmt_size(i.size));
        }
        (i.title.clone(), s.join("   "))
    }
    fn quality_badge(&self) -> String {
        let h = self.p.tracks("video").iter().find(|t| t.on && !t.cover).map_or(0, |t| if t.h > 0 { t.h } else { self.p.int("dheight") });
        match h {
            0 => String::new(),
            2000.. => "4K".into(),
            h => format!("{h}p"),
        }
    }
    fn window_buttons(&mut self, view: bool) {
        let k = if view { self.chrome } else { 1.0 };
        if k < 0.1 {
            return;
        }
        let (w, _) = self.g.size();
        if self.mac() {
            // Medya merkezinde düğmeler kenar çubuğunun içinde durur.
            let (x0, y) = if self.screen == Screen::Home { (32.0, 34.0) } else { (28.0, 26.0) };
            let zone = r(x0 - 14.0, y - 14.0, 68.0, 28.0);
            if self.screen != Screen::Home {
                self.g.panel(r(x0 - 16.0, y - 19.0, 72.0, 38.0), 19.0, k, true);
            }
            let over = self.inside && zone.has(self.mouse);
            for (i, (c, ic, a, tip)) in [(0xff5f57u32, icons::CLOSE, Act::Close, "Kapat"), (0xfebc2e, icons::MINUS, Act::Min, "Küçült"), (0x28c840, if self.zoomed { icons::UNFULL } else { icons::FULL }, Act::Max, "")].into_iter().enumerate() {
                let x = x0 + 20.0 * i as f32;
                let c = if self.active || over { C::hex(c) } else { self.g.theme.fill2.mix(self.g.theme.dim, 0.25) };
                self.g.circle(x, y, 6.5, c.fade(k));
                self.g.ring(r(x - 6.5, y - 6.5, 13.0, 13.0), 6.5, BLACK.a(0.13 * k), 0.8);
                if over {
                    self.g.text(ic, r(x - 8.0, y - 8.0, 16.0, 16.0), Ts::fill(9.0), BLACK.a(0.62 * k));
                }
                self.hot(r(x - 10.0, y - 13.0, 20.0, 26.0), a, tip);
            }
            return;
        }
        // Araç kapsülleriyle aynı hizada cam kapsül; büyütülmüşken isabet alanı ekranın köşesine uzar.
        let q = r(w - 128.0, 7.0, 116.0, 38.0);
        self.g.panel(q, 19.0, k, true);
        let far = if self.zoomed { 12.0 } else { 0.0 };
        for (i, (ic, a, tip)) in [(icons::MINUS, Act::Min, "Küçült"), (if self.zoomed { icons::RESTORE } else { icons::SQUARE }, Act::Max, ""), (icons::CLOSE, Act::Close, "Kapat")].into_iter().enumerate() {
            let c = r(q.x + 5.0 + 36.0 * i as f32, q.y + 3.0, 34.0, 32.0);
            let h = self.hov(c, &a);
            let close = a == Act::Close;
            let t = &self.g.theme;
            let (f, tc) = (if close { C::hex(0xe5484d).a(h.min(1.0)) } else { t.fill.fade(h * 1.4) }, if close && h > 0.4 { WHITE } else { t.text });
            self.g.round(c, 16.0, f.fade(k));
            self.g.text(ic, c, Ts::icon(14.0), tc.fade(k));
            self.hot(r(c.x - 1.0, 0.0, 36.0 + if close { 4.0 + far } else { 0.0 }, 45.0), a, tip);
        }
    }

    // ---------------------------------------------------------------- film şeridi
    fn filmstrip(&mut self, k: f32) {
        if !self.strip_on() {
            return;
        }
        let (w, h) = self.g.size();
        let avail = w - 24.0 - self.panel_a * (PANEL + 12.0);
        let (tw, gap) = (40.0, 4.0);
        let (n, at) = self.strip_n();
        let doc = self.doc();
        let content = n as f32 * (tw + gap) + 44.0;
        let sw = content.min(avail - 20.0).max(120.0);
        let a = r(12.0 + (avail - sw) / 2.0, h - STRIP - 12.0, sw, STRIP);
        self.g.panel(a, 16.0, k, true);
        self.hot(a, Act::Block, "");
        let path = self.item().unwrap().path.clone();
        let to = at as f32;
        if (self.strip_x - to).abs() > 40.0 {
            self.strip_x = to;
        }
        let dt = self.dt;
        if ease(&mut self.strip_x, to, dt, 16.0) {
            self.busy = true;
        }
        let inner = r(a.x + 9.0, a.y + 7.0, a.w - 18.0, a.h - 14.0);
        self.g.clip(inner);
        let pos = self.strip_x;
        // Sığıyorsa ortada sabit, sığmıyorsa seçili olan ortada kalır.
        let base = if content <= sw + 1.0 { inner.x } else { (inner.cx() - tw / 2.0 - pos * (tw + gap) - 13.0).min(inner.x).max(inner.right() - (n as f32 * (tw + gap) + 26.0)) };
        let lo = (((inner.x - base) / (tw + gap)).floor() as i32 - 2).max(0) as usize;
        let hi = ((((inner.right() - base) / (tw + gap)).ceil()).max(0.0) as usize + 1).min(n);
        for j in lo..hi {
            let d = (j as f32 - pos).abs();
            let grow = (1.0 - d).max(0.0);
            // Seçili küçük resim genişler, komşular yumuşakça kayar.
            let shift = if (j as f32) > pos { 26.0 * (j as f32 - pos).min(1.0) } else { 0.0 };
            let c = r(base + j as f32 * (tw + gap) + shift, inner.y + 3.0 * (1.0 - grow), tw + 26.0 * grow, inner.h - 6.0 * (1.0 - grow));
            if c.x > inner.right() || c.right() < inner.x {
                continue;
            }
            if doc {
                self.thumb_key(&page_key(&path, j as u32), Kind::Pdf, c, 5.0, k, true);
            } else {
                self.thumb(j, c, 5.0, k);
            }
            let act = if doc { Act::Tool(Tool::PageSet(j as u32)) } else { Act::Goto(j) };
            let hv = self.hov(c, &act).min(1.0);
            if hv > 0.0 && grow < 0.5 {
                self.g.round(c, 5.0, WHITE.a(0.18 * hv * k));
            }
            if grow > 0.5 {
                let rc = if doc && !self.g.theme.dark { self.g.theme.accent.fade(k) } else { WHITE.a(0.95 * k) };
                self.g.ring(c, 5.0, rc, 2.0);
            }
            let title = if doc { format!("Sayfa {}", j + 1) } else { self.items[j].title.clone() };
            let c2 = r(c.x.max(inner.x), c.y, (c.right().min(inner.right()) - c.x.max(inner.x)).max(0.0), c.h);
            self.hot(c2, act, &title);
        }
        self.g.unclip();
    }
    /// Küçük resmi çizer; yoksa arka planda ister.
    pub fn thumb(&mut self, j: usize, a: R, rad: f32, k: f32) {
        let it = &self.items[j];
        let (key, kind) = (if it.url { it.logo.clone() } else { it.path.to_string_lossy().into_owned() }, it.kind);
        self.thumb_key(&key, kind, a, rad, k, true);
    }
    pub fn thumb_key(&mut self, key: &str, kind: Kind, a: R, rad: f32, k: f32, cover: bool) {
        let fill = self.g.theme.fill;
        match self.thumbs.get(key) {
            Some(Thumb::Ok(i, _)) => {
                if cover { self.g.cover(i, a, rad, k) } else { self.g.contain(i, a, 0.0, k) }
            }
            s => {
                let fail = matches!(s, Some(Thumb::Fail)) || key.is_empty();
                if cover {
                    self.g.round(a, rad, fill.fade(k));
                }
                if fail || kind.is_media() {
                    let ic = match kind {
                        Kind::Audio => icons::MUSIC,
                        Kind::Video => icons::FILM,
                        Kind::Playlist => icons::LIST,
                        _ => icons::IMAGE,
                    };
                    let c = self.g.theme.dim;
                    self.g.text(ic, a, Ts::icon((a.h * 0.32).clamp(12.0, 44.0)), c.fade(k * 0.8));
                }
            }
        }
        if !key.is_empty() {
            self.want.insert(key.to_string());
        }
    }
    fn fetch_thumbs(&mut self) {
        if self.want == self.last_want {
            return;
        }
        let keep: std::collections::HashSet<u64> = self.want.iter().map(hash).collect();
        // Ekrandan çıkanlar kuyruktan düşer: hızlı kaydırmada yalnız görünenler yüklenir.
        self.bg.retain(|t| t == 0 || keep.contains(&t));
        let want = &self.want;
        self.thumbs.retain(|k, t| !matches!(t, Thumb::Wait) || want.contains(k));
        for k in &self.want {
            if self.thumbs.contains_key(k) {
                continue;
            }
            self.thumbs.insert(k.clone(), Thumb::Wait);
            let (tx, key) = (self.tx.clone(), k.clone());
            let logos = self.st.num("logolar", 1.0) > 0.0;
            self.bg.push(0, hash(k), move || {
                let r = if key == LOGO {
                    crate::decode::from_memory(include_bytes!("../varlik/simge.svg"), 256)
                } else if crate::items::is_url(&key) {
                    if logos { crate::net::get(&key, 3 << 20).and_then(|b| crate::decode::from_memory(&b, 320)) } else { Err(String::new()) }
                } else {
                    // '|' ve '?' dosya adında bulunamaz: öne çıkan kart için büyük kapak, belge için sayfa isteği
                    let page = key.strip_prefix('?').and_then(|s| s.split_once('?')).and_then(|(n, p)| Some((n.parse().ok()?, p)));
                    match key.strip_prefix('|') {
                        _ if page.is_some() => {
                            let (n, p) = page.unwrap();
                            let rq = crate::decode::Req { page: n, max: Some((200, 200)), ..crate::decode::Req::full(std::path::Path::new(p)) };
                            crate::decode::decode(&rq).map(|o| std::sync::Arc::try_unwrap(o.pix).unwrap_or_else(|a| crate::decode::shrink(&a, a.w, a.h)))
                        }
                        Some(p) => crate::decode::thumb(std::path::Path::new(p), 1280),
                        None => crate::decode::thumb(std::path::Path::new(&key), 320),
                    }
                };
                tx.send(Msg::Thumb(key, r.and_then(|p| upload(&p))));
            });
        }
        self.last_want = self.want.clone();
    }

    // ---------------------------------------------------------------- animasyon çubuğu
    fn anim_bar(&mut self, k: f32) {
        let Some(a) = &self.anim else { return };
        let (on, cur, n, done, sp) = (a.on, a.cur, a.frames.len(), a.done, a.speed);
        if n < 2 {
            return;
        }
        let ar = self.area();
        let bar = r(ar.cx() - 150.0, ar.bottom() - 52.0, 300.0, 42.0);
        self.g.panel(bar, 13.0, k, true);
        self.hot(bar, Act::Block, "");
        let y = bar.y + 5.0;
        self.ibtn(r(bar.x + 8.0, y, 34.0, 32.0), icons::PREV, Act::Tool(Tool::AnimStep(-1)), "Önceki kare  ,", false, k);
        self.ibtn(r(bar.x + 44.0, y, 34.0, 32.0), if on { icons::PAUSE } else { icons::PLAY }, Act::Tool(Tool::AnimPlay), "Oynat/duraklat  Boşluk", false, k);
        self.ibtn(r(bar.x + 80.0, y, 34.0, 32.0), icons::NEXT, Act::Tool(Tool::AnimStep(1)), "Sonraki kare  .", false, k);
        let c = self.g.theme.dim;
        self.g.text(&format!("Kare {} / {n}{}", cur + 1, if done { "" } else { "…" }), r(bar.x + 120.0, bar.y, 110.0, bar.h), T.c(), c.fade(k));
        let next = match sp { 25 => 50, 50 => 100, 100 => 200, _ => 25 };
        self.tbtn(r(bar.right() - 62.0, bar.y + 8.0, 54.0, 26.0), &format!("{}×", fmt_num(sp as f64 / 100.0, if sp % 100 == 0 { 0 } else if sp == 50 { 1 } else { 2 })), Act::Tool(Tool::AnimSpeed(next)), false, false);
    }
    fn save_pill(&mut self) {
        if self.v.rot == 0 && !self.v.fh && !self.v.fv || self.cur().is_none() || self.anim.is_some() {
            return;
        }
        let a = self.area();
        let jpg = self.kind() == Kind::Jpeg;
        let bar = r(a.cx() - 150.0, a.bottom() - 50.0, 300.0, 42.0);
        self.g.panel(bar, 13.0, 1.0, true);
        self.hot(bar, Act::Block, "");
        self.tbtn(r(bar.x + 6.0, bar.y + 6.0, 88.0, 30.0), "Geri al", Act::ResetEdit, false, false);
        if jpg {
            self.tbtn(r(bar.x + 100.0, bar.y + 6.0, 194.0, 30.0), "Yönü kayıpsız kaydet", Act::SaveRot, false, true);
        } else {
            self.tbtn(r(bar.x + 100.0, bar.y + 6.0, 194.0, 30.0), "Kopyasını kaydet…", Act::Export, false, true);
        }
    }

    // ---------------------------------------------------------------- kırpma ve renk seçici
    fn paint_crop(&mut self, c: R) {
        let (w, h) = self.g.size();
        let (x0, y0) = self.to_screen(c.x, c.y);
        let (x1, y1) = self.to_screen(c.right(), c.bottom());
        let d = BLACK.a(0.55);
        self.g.rect(r(0.0, 0.0, w, y0), d);
        self.g.rect(r(0.0, y1, w, h - y1), d);
        self.g.rect(r(0.0, y0, x0, y1 - y0), d);
        self.g.rect(r(x1, y0, w - x1, y1 - y0), d);
        for i in 1..3 {
            let t = i as f32 / 3.0;
            self.g.line(x0 + (x1 - x0) * t, y0, x0 + (x1 - x0) * t, y1, WHITE.a(0.35), 0.8);
            self.g.line(x0, y0 + (y1 - y0) * t, x1, y0 + (y1 - y0) * t, WHITE.a(0.35), 0.8);
        }
        self.g.ring(r(x0, y0, x1 - x0, y1 - y0), 0.0, WHITE.a(0.9), 1.0);
        for (x, y, sx, sy) in [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x0, y1, 1.0, -1.0), (x1, y1, -1.0, -1.0)] {
            self.g.line(x - sx * 1.5, y, x + sx * 20.0, y, WHITE, 3.5);
            self.g.line(x, y - sy * 1.5, x, y + sy * 20.0, WHITE, 3.5);
        }
        let s = format!("{:.0} × {:.0}", c.w, c.h);
        let tw = self.g.measure(&s, TS, 300.0).0 + 16.0;
        let l = r((x0 + x1 - tw) / 2.0, (y0 + 10.0).max(TOP + 6.0), tw, 22.0);
        self.g.round(l, 6.0, BLACK.a(0.6));
        self.g.text(&s, l, TS.c(), WHITE);
    }
    fn crop_bar(&mut self) {
        let (w, h) = self.g.size();
        let bw = 700f32.min(w - 24.0);
        let bar = r((w - bw) / 2.0, h - 66.0, bw, 52.0);
        self.g.panel(bar, 15.0, 1.0, true);
        self.hot(bar, Act::Block, "");
        let q = self.crop.as_ref().map_or(0, |c| c.ratio);
        let v: Vec<Btn> = ["Serbest", "Özgün", "1:1", "4:3", "16:9", "4:5", "9:16"].iter().enumerate().map(|(i, l)| bo(*l, Act::CropRatio(i as u8), q == i as u8)).collect();
        self.seg(r(bar.x + 10.0, bar.y + 11.0, bw - 272.0, 30.0), &v);
        self.tbtn(r(bar.right() - 250.0, bar.y + 11.0, 70.0, 30.0), "Vazgeç", Act::Crop, false, false);
        self.tbtn(r(bar.right() - 172.0, bar.y + 11.0, 162.0, 30.0), "Kopya olarak kaydet…", Act::CropSave, false, true);
    }
    fn loupe(&mut self) {
        let Some(((x, y), c)) = self.pixel() else { return };
        let (w, h) = self.g.size();
        let (mx, my) = self.mouse;
        let a = r((mx + 20.0).min(w - 190.0), (my + 20.0).min(h - 74.0), 176.0, 58.0);
        self.g.panel(a, 12.0, 1.0, true);
        let col = C(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0);
        let s = r(a.x + 9.0, a.y + 9.0, 40.0, 40.0);
        self.g.round(s, 8.0, col);
        self.g.ring(s, 8.0, WHITE.a(0.3), 1.0);
        let (t, d) = (self.g.theme.text, self.g.theme.dim);
        self.g.text(&format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]), r(a.x + 58.0, a.y + 9.0, 112.0, 20.0), Ts::new(14.0, 600), t);
        self.g.text(&format!("{} {} {}  ({x}, {y})", c[0], c[1], c[2]), r(a.x + 58.0, a.y + 29.0, 114.0, 18.0), Ts::new(10.5, 400), d);
    }

    // ---------------------------------------------------------------- video
    fn video_state(&mut self, pic: bool) {
        let (w, h) = self.g.size();
        let failed = self.toast.as_ref().is_some_and(|t| t.bad);
        if self.shown && !pic || self.shown && !self.p.has_video() && !pic {
            // Yalnız ses: büyük başlık
            let m = self.p.v.get("metadata");
            let g = |k: &str| m.map(|m| [k, &k.to_uppercase(), &format!("{}{}", k[..1].to_uppercase(), &k[1..])].iter().map(|k| m.get(k).str().to_string()).find(|s| !s.is_empty()).unwrap_or_default()).unwrap_or_default();
            let (ti, ar, al) = (g("title"), g("artist"), g("album"));
            let cy = h * 0.42;
            let w = w - self.panel_a * (PANEL + 12.0);
            let sq = r(w / 2.0 - 90.0, cy - 130.0, 180.0, 180.0);
            self.g.shadow(sq, 28.0, 34.0, 0.4);
            self.g.round(sq, 28.0, WHITE.a(0.16));
            self.g.edge(sq, 28.0, 1.0);
            self.g.text(icons::MUSIC, sq, Ts::fill(76.0), WHITE.a(0.92));
            let stem = || std::path::Path::new(&self.p.title).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let name = if ti.is_empty() { stem() } else { ti };
            self.g.text(&name, r(40.0, cy + 68.0, w - 80.0, 32.0), Ts::new(22.0, 600).c(), WHITE.a(0.95));
            self.g.text(&[ar, al].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  ·  "), r(40.0, cy + 100.0, w - 80.0, 22.0), Ts::new(14.0, 400).c(), WHITE.a(0.6));
        }
        let wait = !self.shown && !failed || self.p.flag("paused-for-cache");
        if wait && self.buffering.elapsed().as_millis() > 180 {
            self.spinner(w / 2.0, h / 2.0, 20.0);
            if self.p.flag("paused-for-cache") {
                self.g.text(&format!("Arabelleğe alınıyor  %{}", self.p.int("cache-buffering-state")), r(0.0, h / 2.0 + 30.0, w, 22.0), T.c(), WHITE.a(0.8));
            }
        } else if wait {
            self.busy = true;
        }
    }
    fn hud(&mut self, k: f32) {
        let (w, h) = self.g.size();
        let avail = w - self.panel_a * (PANEL + 12.0);
        let bw = 680f32.min(avail - 32.0);
        let a = r((avail - bw) / 2.0, h - 112.0, bw, 92.0);
        self.g.panel(a, 18.0, k, true);
        if k < 0.3 {
            return;
        }
        self.hot(a, Act::Block, "");
        let (t, d) = (self.g.theme.text, self.g.theme.dim);
        let (pos, dur) = (self.p.num("time-pos"), self.p.num("duration"));
        let live = dur <= 0.0 && self.shown;
        // zaman çubuğu
        let sy = a.y + 10.0;
        self.g.text(&fmt_time(pos), r(a.x + 14.0, sy, 62.0, 22.0), Ts::new(12.0, 500), t.fade(k));
        if live {
            self.g.circle(a.right() - 62.0, sy + 11.0, 3.5, C::hex(0xff453a).a(k));
            self.g.text("Canlı", r(a.right() - 78.0, sy, 64.0, 22.0), Ts::new(12.0, 600).r(), t.fade(k));
        } else {
            self.g.text(&fmt_time(dur), r(a.right() - 76.0, sy, 62.0, 22.0), Ts::new(12.0, 500).r(), d.fade(k));
        }
        let s = r(a.x + 74.0, sy, bw - 148.0, 22.0);
        if dur > 0.0 {
            let x = |v: f64| s.x + s.w * (v / dur).clamp(0.0, 1.0) as f32;
            let c = self.p.num("demuxer-cache-time");
            let v = if let Drag::Slide(Sl::Seek, sr) = self.drag { ((self.mouse.0 - sr.x) / sr.w).clamp(0.0, 1.0) } else { (pos / dur) as f32 };
            self.track(s, Sl::Seek, v, 0.0, 4.0, k);
            if c > pos {
                self.g.round(r(x(pos), s.cy() - 2.0, x(c) - x(pos), 4.0), 2.0, WHITE.a(0.20 * k));
            }
            if let (Some(p0), p1) = self.p.ab {
                let e = p1.unwrap_or(pos);
                self.g.rect(r(x(p0), s.cy() - 6.0, (x(e) - x(p0)).max(2.0), 12.0), C::hex(0xffd60a).a(0.35 * k));
                for m in [Some(p0), p1].into_iter().flatten() {
                    self.g.rect(r(x(m) - 1.0, s.cy() - 8.0, 2.0, 16.0), C::hex(0xffd60a).a(k));
                }
            }
            let ch: Vec<f64> = self.p.v.get("chapter-list").map(|l| l.list().iter().map(|c| c.get("time").num()).collect()).unwrap_or_default();
            for c in ch.iter().filter(|c| **c > 0.5) {
                self.g.rect(r(x(*c) - 0.75, s.cy() - 3.0, 1.5, 6.0), BLACK.a(0.6 * k));
            }
            if s.has(self.mouse) {
                let v = ((self.mouse.0 - s.x) / s.w) as f64 * dur;
                let mut l = fmt_time(v);
                if let Some(i) = ch.iter().rposition(|c| *c <= v) {
                    let n = self.p.v["chapter-list"].list()[i].get("title").str().to_string();
                    if !n.is_empty() {
                        l = format!("{l}  {n}");
                    }
                }
                let tw = self.g.measure(&l, TS, 300.0).0 + 16.0;
                let b = r((self.mouse.0 - tw / 2.0).clamp(4.0, w - tw - 4.0), a.y - 30.0, tw, 24.0);
                self.g.round(b, 7.0, BLACK.a(0.78 * k));
                self.g.text(&l, b, TS.c(), WHITE.a(k));
            }
        } else {
            self.g.round(r(s.x, s.cy() - 2.0, s.w, 4.0), 2.0, WHITE.a(0.15 * k));
        }
        // düğmeler
        let y = a.y + 42.0;
        let m = a.cx();
        let many = self.items.len() > 1;
        let pl = r(m - 21.0, y - 1.0, 42.0, 40.0);
        self.ibtn(pl, if self.p.flag("pause") { icons::PLAY } else { icons::PAUSE }, Act::Play, "Oynat/duraklat  Boşluk", false, k);
        self.ibtn(r(m - 62.0, y + 1.0, 36.0, 36.0), icons::GO_BACK, Act::Skip(-10), "10 saniye geri", false, k);
        self.ibtn(r(m + 26.0, y + 1.0, 36.0, 36.0), icons::GO_FWD, Act::Skip(30), "30 saniye ileri", false, k);
        if many {
            self.ibtn(r(m - 100.0, y + 1.0, 36.0, 36.0), icons::PREV, Act::Prev, "Önceki  PgUp", false, k);
            self.ibtn(r(m + 64.0, y + 1.0, 36.0, 36.0), icons::NEXT, Act::Next, "Sonraki  PgDn", false, k);
        }
        let mute = self.p.flag("mute") || self.vol <= 0.0;
        self.ibtn(r(a.x + 8.0, y + 1.0, 36.0, 36.0), if mute { icons::MUTE } else if self.vol < 34.0 { icons::VOL0 } else if self.vol < 67.0 { icons::VOL1 } else { icons::VOL2 }, Act::Mute, "Sesi kapat  M", false, k);
        if bw > 430.0 {
            let v = if mute { 0.0 } else { self.vol / 130.0 };
            self.track(r(a.x + 48.0, y + 9.0, 92.0f32.min(m - 100.0 - a.x - 60.0), 20.0), Sl::Volume, v, 0.0, 4.0, k);
        }
        let mut rx = a.right() - 8.0;
        rx -= 36.0;
        self.ibtn(r(rx, y + 1.0, 36.0, 36.0), if self.full { icons::UNFULL } else { icons::FULL }, Act::Full, "Tam ekran  F", false, k);
        if bw > 430.0 {
            let lp = self.p.str("loop-file") == "inf";
            rx -= 38.0;
            self.ibtn(r(rx, y + 1.0, 36.0, 36.0), icons::LOOP, Act::Loop, "Bu dosyayı tekrarla  L", lp, k);
            let sp = self.p.num("speed").max(0.01);
            let l = format!("{}×", fmt_num(sp, if (sp * 10.0).fract().abs() > 0.01 { 2 } else if sp.fract() > 0.01 { 1 } else { 0 }));
            rx -= 52.0;
            let b = r(rx, y + 6.0, 48.0, 26.0);
            let h = self.hov(b, &Act::Menu(Menu::Speed));
            let f = self.g.theme.fill;
            self.g.round(b, 7.0, f.fade(k * (0.8 + h)));
            self.g.text(&l, b, Ts::new(12.0, 600).c(), if sp != 1.0 { self.g.theme.accent.fade(k) } else { t.fade(k) });
            self.hot(b, Act::Menu(Menu::Speed), "Oynatma hızı  [ ]");
        }
    }

    // ---------------------------------------------------------------- denetçi paneli
    pub fn panel_rect(&self) -> R {
        let (w, h) = self.g.size();
        r(w - self.panel_a * (PANEL + 12.0), TOP + 12.0, PANEL, h - TOP - 24.0)
    }
    fn panel(&mut self, _k: f32) {
        if self.panel_a < 0.01 {
            return;
        }
        let a = self.panel_rect();
        let tab = self.panel.unwrap_or(self.last_tab);
        self.last_tab = tab;
        self.g.panel(a, 16.0, 1.0, true);
        self.hot(a, Act::Block, "");
        let tabs: Vec<Btn> = if self.video {
            vec![bo("Bilgi", Act::Panel(Tab::Info), tab == Tab::Info), bo("Altyazı", Act::Panel(Tab::Subs), tab == Tab::Subs), bo("Görüntü", Act::Panel(Tab::Picture), tab == Tab::Picture), bo("Araçlar", Act::Panel(Tab::Tools), tab == Tab::Tools)]
        } else {
            vec![bo("Bilgi", Act::Panel(Tab::Info), tab == Tab::Info), bo("Düzenle", Act::Panel(Tab::Edit), tab == Tab::Edit), bo("Araçlar", Act::Panel(Tab::Tools), tab == Tab::Tools)]
        };
        self.seg(r(a.x + 12.0, a.y + 12.0, a.w - 24.0, 30.0), &tabs);
        let body = r(a.x, a.y + 50.0, a.w, a.h - 56.0);
        self.g.clip(body);
        let n0 = self.hot.len();
        let (x, w) = (a.x + 16.0, a.w - 32.0);
        let y0 = body.y + 6.0 - self.panel_y;
        let y1 = match tab {
            Tab::Info if self.video => self.info_media(x, y0, w),
            Tab::Info => self.info_image(x, y0, w),
            Tab::Edit => self.edit_panel(x, y0, w),
            Tab::Subs => self.subs_panel(x, y0, w),
            Tab::Picture => self.picture_panel(x, y0, w),
            Tab::Tools if self.video => self.tools_media(x, y0, w),
            Tab::Tools => self.tools_image(x, y0, w),
        };
        self.panel_h = y1 - y0;
        self.panel_y = self.panel_y.min((self.panel_h - body.h + 12.0).max(0.0));
        self.g.unclip();
        // Kaydırmayla görünmez kalan düğmeler tıklanamaz.
        for h in &mut self.hot[n0..] {
            let (t, b) = (h.r.y.max(body.y), h.r.bottom().min(body.bottom()));
            h.r.y = t;
            h.r.h = (b - t).max(0.0);
        }
        if self.panel_h > body.h {
            let th = (body.h * body.h / self.panel_h).max(30.0);
            let ty = body.y + (body.h - th) * (self.panel_y / (self.panel_h - body.h + 12.0)).clamp(0.0, 1.0);
            let c = self.g.theme.fill2;
            self.g.round(r(a.right() - 7.0, ty, 3.5, th), 1.75, c);
        }
    }
    fn p_title(&mut self, x: f32, y: f32, w: f32, s: &str) -> f32 {
        let c = self.g.theme.text;
        self.g.text(s, r(x, y + 10.0, w, 20.0), TB, c);
        y + 36.0
    }
    fn p_row(&mut self, x: f32, y: f32, w: f32, l: &str, v: &str) -> f32 {
        if v.is_empty() {
            return y;
        }
        let (t, d) = (self.g.theme.text, self.g.theme.dim);
        let lw = (self.g.measure(l, TS, w).0 + 12.0).min(w * 0.48);
        self.g.text(l, r(x, y, lw, 22.0), TS, d);
        self.g.text(v, r(x + lw, y, w - lw, 22.0), TS.r(), t);
        y + 23.0
    }
    pub fn p_note(&mut self, x: f32, y: f32, w: f32, s: &str) -> f32 {
        let c = self.g.theme.dim;
        let h = self.g.measure(s, TS.wrap(), w).1;
        self.g.text(s, r(x, y, w, h + 2.0), TS.wrap(), c);
        y + h + 10.0
    }
    pub fn p_btns(&mut self, x: f32, y: f32, w: f32, v: &[Btn]) -> f32 {
        // Düğmeler satıra sığdığı kadar dizilir, satırlar iki yana yaslanır.
        let ws: Vec<f32> = v.iter().map(|b| self.g.measure(&b.0, Ts::new(12.5, 600), 400.0).0 + 22.0).collect();
        let (mut i, mut y) = (0, y);
        while i < v.len() {
            let (mut j, mut sum) = (i, 0.0);
            while j < v.len() && (j == i || sum + ws[j] + 6.0 <= w) {
                sum += ws[j] + if j > i { 6.0 } else { 0.0 };
                j += 1;
            }
            let extra = ((w - sum) / (j - i) as f32).max(0.0);
            let mut cx = x;
            for q in i..j {
                let bw = (ws[q] + extra).min(w);
                self.tbtn(r(cx, y, bw, 30.0), &v[q].0, v[q].1.clone(), v[q].2, false);
                cx += bw + 6.0;
            }
            y += 36.0;
            i = j;
        }
        y + 2.0
    }
    fn p_slider(&mut self, x: f32, y: f32, w: f32, l: &str, s: Sl) -> f32 {
        let (v, txt) = self.sl_get(s);
        let (t, d) = (self.g.theme.text, self.g.theme.dim);
        self.g.text(l, r(x, y, w * 0.6, 20.0), TS, t);
        let vr = r(x + w - 90.0, y, 90.0, 20.0);
        self.g.text(&txt, vr, TS.r(), d);
        self.hot(vr, Act::SlReset(s), "Sıfırla");
        let from = if matches!(s, Sl::Page | Sl::Quality | Sl::SubSize | Sl::SubPos | Sl::SubOutline | Sl::Volume) { 0.0 } else { 0.5 };
        self.track(r(x + 7.0, y + 20.0, w - 14.0, 20.0), s, v.clamp(0.0, 1.0), from, 4.0, 1.0);
        y + 46.0
    }
    pub fn p_toggle(&mut self, x: f32, y: f32, w: f32, l: &str, on: bool, act: Act) -> f32 {
        let a = r(x, y, w, 30.0);
        let t = self.g.theme.text;
        self.g.text(l, r(x, y, w - 50.0, 30.0), TS, t);
        let id = hash(&(l, "anahtar"));
        let dt = self.dt;
        let v = self.fx.entry(id).or_insert(on as u8 as f32);
        if ease(v, on as u8 as f32, dt, 20.0) {
            self.busy = true;
        }
        let v = *v;
        let s = r(x + w - 38.0, y + 4.0, 38.0, 22.0);
        let c = self.g.theme.fill2.mix(C::hex(0x30d158), v);
        self.g.round(s, 11.0, c);
        self.g.circle(s.x + 11.0 + 16.0 * v, s.cy() + 0.6, 9.4, BLACK.a(0.2));
        self.g.circle(s.x + 11.0 + 16.0 * v, s.cy(), 9.0, WHITE);
        self.hot(a, act, "");
        y + 34.0
    }

    fn info_image(&mut self, x: f32, y: f32, w: f32) -> f32 {
        self.ask_meta();
        let Some(i) = self.item().cloned() else { return y };
        let mut y = y;
        // histogram
        if let Some(c) = self.cur() {
            let hist = c.hist.clone();
            let a = r(x, y + 4.0, w, 76.0);
            let f = self.g.theme.fill;
            self.g.round(a, 10.0, f);
            for (k, col) in [(0usize, C::hex(0xff453a)), (1, C::hex(0x30d158)), (2, C::hex(0x0a84ff))] {
                let mut p = vec![(a.x + 6.0, a.bottom() - 5.0)];
                for b in 0..64 {
                    let v = hist[k][b * 4..b * 4 + 4].iter().sum::<f32>() / 4.0;
                    p.push((a.x + 6.0 + (a.w - 12.0) * b as f32 / 63.0, a.bottom() - 5.0 - v * (a.h - 12.0)));
                }
                p.push((a.right() - 6.0, a.bottom() - 5.0));
                self.g.poly(&p, col.a(0.42));
            }
            y = a.bottom() + 6.0;
        }
        y = self.p_title(x, y, w, "Dosya");
        y = self.p_row(x, y, w, "Tür", &format!("{} (.{})", i.kind.label(), ext_of(&i.path)));
        if let Some(c) = self.cur() {
            let (n, inf) = (c.info.nat, c.info.clone());
            let ms = c.ms;
            let q = n.0 as f64 * n.1 as f64 / 1e6;
            y = self.p_row(x, y, w, "Ölçü", &if i.kind == Kind::Pdf { String::new() } else if q >= 1.0 && i.kind != Kind::Svg { format!("{} × {}  ({} MP)", n.0, n.1, fmt_num(q, 1)) } else { format!("{} × {}", n.0, n.1) });
            y = self.p_row(x, y, w, "Boyut", &fmt_size(i.size));
            y = self.p_row(x, y, w, "Değiştirilme", &fmt_date(i.time));
            for (l, v) in &inf.facts {
                y = self.p_row(x, y, w, l, v);
            }
            if inf.embedded {
                y = self.p_row(x, y, w, "Gösterilen", "Gömülü önizleme");
            }
            if self.anim.as_ref().is_some_and(|a| a.shrunk) {
                y = self.p_row(x, y, w, "Animasyon", "Bellek için küçültüldü");
            }
            y = self.p_row(x, y, w, "Açılma süresi", &format!("{ms:.0} ms"));
        }
        y = self.p_row(x, y, w, "Klasör", &i.path.parent().map(file_name).unwrap_or_default());
        let meta = self.meta.as_ref().filter(|m| m.0 == i.path).map(|m| (m.1.clone(), m.2));
        if let Some((v, gps)) = meta {
            if !v.is_empty() {
                y = self.p_title(x, y, w, "Çekim bilgileri");
                for (l, t) in &v {
                    y = self.p_row(x, y, w, l, t);
                }
            }
            if gps.is_some() {
                y = self.p_btns(x, y + 8.0, w, &[b("Konumu haritada aç", Act::Tool(Tool::Map))]);
                y = self.p_note(x, y, w, "Konum bilgisi openstreetmap.org adresine tarayıcınızla gönderilir.");
            }
        }
        self.p_btns(x, y + 8.0, w, &[b("Klasörde göster", Act::Tool(Tool::Reveal)), b("Yolu kopyala", Act::Tool(Tool::CopyPath))])
    }
    fn info_media(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let Some(i) = self.item().cloned() else { return y };
        let mut y = self.p_title(x, y - 6.0, w, "Canlı değerler");
        let (vb, ab) = (self.p.int("video-bitrate"), self.p.int("audio-bitrate"));
        let rate = |v: i64| if v > 0 { fmt_rate(v) } else { String::new() };
        y = self.p_row(x, y, w, "Görüntü bit hızı", &rate(vb));
        y = self.p_row(x, y, w, "Ses bit hızı", &rate(ab));
        let dur = self.p.num("duration");
        if i.size > 0 && dur > 1.0 {
            y = self.p_row(x, y, w, "Ortalama", &fmt_rate((i.size as f64 * 8.0 / dur) as i64));
        }
        let cs = self.p.int("cache-speed");
        if i.url {
            y = self.p_row(x, y, w, "İndirme hızı", &format!("{}/sn", fmt_size(cs.max(0) as u64)));
            y = self.p_row(x, y, w, "Arabellek", &format!("{} sn", fmt_num(self.p.num("demuxer-cache-duration"), 1)));
        }
        y = self.p_row(x, y, w, "Atlanan kare", &self.p.int("frame-drop-count").to_string());
        let hw = match self.p.str("hwdec-current") {
            "" | "no" => "İşlemci".to_string(),
            v => format!("Ekran kartı ({v})"),
        };
        y = self.p_row(x, y, w, "Çözen", &hw);
        y = self.p_title(x, y, w, "Dosya");
        if self.p.has_video() {
            y = self.p_row(x, y, w, "Görüntü", &format!("{} × {}", self.p.int("dwidth"), self.p.int("dheight")));
            let f = self.p.num("container-fps");
            if f > 0.0 {
                y = self.p_row(x, y, w, "Kare hızı", &format!("{} fps", fmt_num(f, if f.fract() > 0.01 { 3 } else { 0 })));
            }
            y = self.p_row(x, y, w, "Görüntü kodeği", &self.p.str("video-format").to_uppercase());
            let vp = self.p.v.get("video-params").cloned().unwrap_or(crate::mpv::Val::None);
            let gm = vp.get("gamma").str().to_string();
            y = self.p_row(x, y, w, "Renk", &format!("{}{}", vp.get("primaries").str(), match gm.as_str() { "pq" => "  HDR10", "hlg" => "  HLG", _ => "" }));
        }
        y = self.p_row(x, y, w, "Ses kodeği", &self.p.str("audio-codec-name").to_uppercase());
        if let Some(a) = self.p.v.get("audio-params").cloned() {
            let sr = a.get("samplerate").int();
            if sr > 0 {
                y = self.p_row(x, y, w, "Ses biçimi", &format!("{} kHz, {} kanal", fmt_num(sr as f64 / 1000.0, 1), a.get("channel-count").int()));
            }
        }
        let (ff, ex) = (self.p.str("file-format").to_string(), ext_of(&i.path));
        // "mov,mp4,m4a…" gibi ailelerde dosyanın kendi türü gösterilir.
        let cont = if !i.url && ff.split(',').any(|f| f == ex) { ex } else { ff.split(',').next().unwrap_or("").to_string() };
        y = self.p_row(x, y, w, "Kapsayıcı", &cont.to_uppercase());
        if i.size > 0 {
            y = self.p_row(x, y, w, "Boyut", &fmt_size(i.size));
            y = self.p_row(x, y, w, "Değiştirilme", &fmt_date(i.time));
        }
        let v = if i.url { vec![b("Adresi kopyala", Act::Tool(Tool::CopyPath))] } else { vec![b("Klasörde göster", Act::Tool(Tool::Reveal)), b("Yolu kopyala", Act::Tool(Tool::CopyPath))] };
        self.p_btns(x, y + 8.0, w, &v)
    }
    fn edit_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.p_title(x, y - 6.0, w, "Yön");
        y = self.p_btns(x, y, w, &[b("Sola", Act::Rot(-1)), b("Sağa", Act::Rot(1)), bo("Yatay ayna", Act::Flip(true), self.v.fh), bo("Dikey ayna", Act::Flip(false), self.v.fv), b("Kırp…", Act::Crop)]);
        y = self.p_title(x, y, w, "Işık ve renk");
        for (l, s) in [("Pozlama", Sl::Exposure), ("Kontrast", Sl::Contrast), ("Doygunluk", Sl::Saturation), ("Sıcaklık", Sl::Temp)] {
            y = self.p_slider(x, y, w, l, s);
        }
        y = self.p_btns(x, y, w, &[b("Tüm düzenlemeleri sıfırla", Act::ResetEdit)]);
        y = self.p_title(x, y, w, "Dışa aktar");
        let v: Vec<Btn> = Fmt::ALL.iter().map(|f| bo(f.label(), Act::ExFmt(*f), self.ex_fmt == *f)).collect();
        y = self.p_btns(x, y, w, &v);
        let v: Vec<Btn> = [100, 75, 50, 25].iter().map(|s| bo(format!("%{s}"), Act::ExScale(*s), self.ex_scale == *s)).collect();
        self.seg(r(x, y, w, 30.0), &v);
        y += 40.0;
        if self.ex_fmt.lossy() {
            y = self.p_slider(x, y, w, "Kalite", Sl::Quality);
        }
        if let Some((dw, dh)) = self.dims() {
            let k = self.ex_scale as f32 / 100.0;
            y = self.p_row(x, y, w, "Çıktı ölçüsü", &format!("{:.0} × {:.0}", dw * k, dh * k));
        }
        self.tbtn(r(x, y + 4.0, w, 34.0), "Kopyasını kaydet…", Act::Export, false, true);
        self.p_note(x, y + 48.0, w, "Özgün dosya değişmez, kopya oluşturulur.")
    }
    fn tools_image(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let k = self.kind();
        let mut y = y - 6.0;
        if self.cur().is_none() {
            // Açılamayan dosyada işe yarayacak tek araç budur.
            y = self.p_title(x, y, w, "Genel");
            return self.p_btns(x, y, w, &[b("Birlikte aç…", Act::Tool(Tool::OpenWith))]);
        }
        let info = self.cur().map(|c| c.info.clone()).unwrap_or_default();
        let alpha = self.cur().is_some_and(|c| !c.img.opaque);
        let jpeg_out = |a: &str| b(a, Act::Tool(Tool::Quick(Fmt::Jpeg)));
        let png_out = b("PNG'ye çevir", Act::Tool(Tool::Quick(Fmt::Png)));
        y = self.p_title(x, y, w, &format!("{} araçları", k.label()));
        if self.anim.is_some() {
            y = self.p_btns(x, y, w, &[b("Bu kareyi kaydet…", Act::Tool(Tool::FrameSave)), b("Tüm kareleri PNG yap", Act::Tool(Tool::FramesAll)), b("MP4 videoya çevir…", Act::Tool(Tool::AnimMp4))]);
            let sp = self.anim.as_ref().map_or(100, |a| a.speed);
            let v: Vec<Btn> = [25, 50, 100, 200].iter().map(|s| bo(format!("{}×", fmt_num(*s as f64 / 100.0, if s % 100 == 0 { 0 } else if *s == 50 { 1 } else { 2 })), Act::Tool(Tool::AnimSpeed(*s)), sp == *s)).collect();
            self.seg(r(x, y, w, 30.0), &v);
            y += 42.0;
        }
        match k {
            Kind::Jpeg => {
                y = self.p_btns(x, y, w, &[b("Konum ve kişisel bilgileri sil", Act::Tool(Tool::Strip))]);
                y = self.p_note(x, y, w, "Temiz bir kopya oluşturur. Pikseller yeniden sıkıştırılmaz.");
                y = self.p_title(x, y, w, "Dosya boyutunu küçült");
                y = self.p_btns(x, y, w, &[b("500 KB altı", Act::Tool(Tool::Under(500))), b("1 MB altı", Act::Tool(Tool::Under(1000))), b("2 MB altı", Act::Tool(Tool::Under(2000)))]);
            }
            Kind::Png => {
                let mut v = vec![jpeg_out("JPEG'e çevir"), b("Kişisel bilgileri sil", Act::Tool(Tool::Strip)), b("Simge yap (.ico)", Act::Tool(Tool::Ico))];
                if alpha {
                    v.insert(0, b("Saydam kenarları kırp", Act::Tool(Tool::Trim)));
                }
                y = self.p_btns(x, y, w, &v);
            }
            Kind::Webp => y = self.p_btns(x, y, w, &[jpeg_out("JPEG'e çevir"), png_out, b("Kişisel bilgileri sil", Act::Tool(Tool::Strip))]),
            Kind::Heif | Kind::Jxl | Kind::Other | Kind::Gif => y = self.p_btns(x, y, w, &[jpeg_out("JPEG'e çevir"), png_out]),
            Kind::Tiff => y = self.p_btns(x, y, w, &[jpeg_out("JPEG'e çevir"), png_out]),
            Kind::Ico => y = self.p_btns(x, y, w, &[b("Bu boyutu PNG yap", Act::Tool(Tool::Quick(Fmt::Png)))]),
            Kind::Raw => {
                let v = [bo("Hızlı önizleme", Act::Tool(Tool::Develop(false)), !self.develop), bo("RAW işle", Act::Tool(Tool::Develop(true)), self.develop)];
                self.seg(r(x, y, w, 30.0), &v);
                y = self.p_note(x, y + 40.0, w, "Önizleme makinenin kendi JPEG'idir ve anında açılır. RAW işleme algılayıcı verisini çözer, daha uzun sürer.");
                y = self.p_btns(x, y, w, &[b("Gömülü JPEG'i çıkar", Act::Tool(Tool::RawJpeg)), jpeg_out("JPEG'e çevir")]);
            }
            Kind::Pdf => {
                y = self.p_btns(x, y, w, &[bo("Sayfayı sığdır", Act::Fit, self.v.fit), b("Genişliğe sığdır", Act::Tool(Tool::FitWidth))]);
                if info.pages > 1 {
                    y = self.p_slider(x, y + 4.0, w, "Sayfa", Sl::Page);
                    y = self.p_btns(x, y, w, &[b("Önceki", Act::Tool(Tool::Page(-1))), b("Sonraki", Act::Tool(Tool::Page(1))), b("Sayfaya git…", Act::Tool(Tool::GoTo))]);
                }
                y = self.p_title(x, y, w, "Görüntüye çevir (300 dpi)");
                y = self.p_btns(x, y, w, &[b("Bu sayfayı PNG yap", Act::Tool(Tool::Quick(Fmt::Png))), jpeg_out("Bu sayfayı JPEG yap")]);
                if info.pages > 1 {
                    y = self.p_btns(x, y, w, &[b("Tüm sayfaları PNG yap", Act::Tool(Tool::PagesAll))]);
                }
            }
            Kind::Svg => {
                y = self.p_btns(x, y, w, &[b("PNG 512", Act::Tool(Tool::SvgPng(512))), b("PNG 1024", Act::Tool(Tool::SvgPng(1024))), b("PNG 2048", Act::Tool(Tool::SvgPng(2048))), b("PNG 4096", Act::Tool(Tool::SvgPng(4096)))]);
                y = self.p_btns(x, y, w, &[b("SVG kodunu kopyala", Act::Tool(Tool::SvgCopy)), b("Simge yap (.ico)", Act::Tool(Tool::Ico))]);
            }
            Kind::Psd => {
                y = self.p_btns(x, y, w, &[png_out, jpeg_out("JPEG'e çevir")]);
                if !info.layers.is_empty() {
                    y = self.p_title(x, y, w, "Katmanlar");
                    let mut v = vec![bo("Birleşik görüntü", Act::Tool(Tool::Layer(None)), self.layer.is_none())];
                    v.extend(info.layers.iter().enumerate().rev().take(200).map(|(i, n)| bo(if n.is_empty() { format!("Katman {}", i + 1) } else { n.clone() }, Act::Tool(Tool::Layer(Some(i))), self.layer == Some(i))));
                    for q in v {
                        self.tbtn(r(x, y, w, 28.0), &q.0, q.1, q.2, false);
                        y += 32.0;
                    }
                    if self.layer.is_some() {
                        y = self.p_btns(x, y + 4.0, w, &[b("Bu katmanı PNG olarak kaydet", Act::Tool(Tool::LayerSave))]);
                    }
                }
            }
            Kind::Hdr => {
                y = self.p_slider(x, y, w, "Pozlama (HDR)", Sl::HdrEv);
                y = self.p_note(x, y, w, "Kayan noktalı ışık verisinden hesaplanır; karanlık ve parlak ayrıntıları geri getirir.");
                y = self.p_btns(x, y, w, &[jpeg_out("Bu pozlamayla JPEG yap"), png_out]);
            }
            _ => {}
        }
        if info.pages > 1 && k != Kind::Pdf {
            let sizes = info.page_sizes.clone();
            y = self.p_title(x, y, w, &if k == Kind::Ico { format!("{} boyut", info.pages) } else { format!("Sayfa {} / {}", info.page + 1, info.pages) });
            if info.pages <= 24 {
                let v: Vec<Btn> = (0..info.pages).map(|i| bo(if k == Kind::Ico { sizes.get(i as usize).map_or(String::new(), |s| format!("{}×{}", s.0, s.1)) } else { (i + 1).to_string() }, Act::Tool(Tool::PageSet(i)), i == info.page)).collect();
                y = self.p_btns(x, y, w, &v);
            } else {
                y = self.p_btns(x, y, w, &[b("Önceki sayfa", Act::Tool(Tool::Page(-1))), b("Sonraki sayfa", Act::Tool(Tool::Page(1)))]);
            }
            y = self.p_btns(x, y, w, &[b("Tümünü PNG olarak kaydet", Act::Tool(Tool::PagesAll))]);
        }
        if alpha || k == Kind::Svg {
            y = self.p_title(x, y, w, "Saydam zemin");
            let z = self.st.num("zemin", 0.0) as u8;
            let v: Vec<Btn> = ["Dama", "Beyaz", "Siyah", "Yok"].iter().enumerate().map(|(i, l)| bo(*l, Act::Tool(Tool::Bg(i as u8)), z == i as u8)).collect();
            self.seg(r(x, y, w, 30.0), &v);
            y += 42.0;
        }
        y = self.p_title(x, y, w, "Genel");
        self.p_btns(x, y, w, &[bo("Renk seçici", Act::Tool(Tool::Pick), self.picking), b("Kopyala", Act::Copy), b("Duvar kâğıdı yap", Act::Tool(Tool::Wallpaper)), b("Yazdır…", Act::Tool(Tool::Print)), b("Birlikte aç…", Act::Tool(Tool::OpenWith))])
    }
    fn subs_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.p_title(x, y - 6.0, w, "Altyazı seç");
        let t = self.p.tracks("sub");
        let none = !t.iter().any(|t| t.on && !t.second);
        self.tbtn(r(x, y, w, 28.0), "Kapalı", Act::Track("sid", 0), none, false);
        y += 32.0;
        for q in &t {
            self.tbtn(r(x, y, w, 28.0), &q.label, Act::Track("sid", q.id), q.on && !q.second, false);
            y += 32.0;
        }
        y = self.p_btns(x, y + 2.0, w, &[b("Dosyadan altyazı ekle…", Act::SubLoad)]);
        if t.len() > 1 {
            y = self.p_title(x, y, w, "İkinci altyazı (üstte)");
            let mut v = vec![bo("Yok", Act::Track("secondary-sid", 0), !t.iter().any(|t| t.second))];
            v.extend(t.iter().map(|q| bo(q.label.split(" · ").next().unwrap_or("").to_string() + &format!(" {}", q.id), Act::Track("secondary-sid", q.id), q.second)));
            y = self.p_btns(x, y, w, &v);
        }
        y = self.p_title(x, y, w, "Zamanlama");
        y = self.p_slider(x, y, w, "Gecikme", Sl::SubDelay);
        y = self.p_title(x, y, w, "Görünüm");
        self.subs_look(x, y, w)
    }
    /// Altyazı biçimi: oynatıcı panelinde ve Ayarlar sayfasında ortak.
    pub fn subs_look(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.p_slider(x, y, w, "Boyut", Sl::SubSize);
        y = self.p_slider(x, y, w, "Dikey konum", Sl::SubPos);
        let boxed = self.st.num("altyazi_kutu", 0.0) > 0.0;
        if !boxed {
            y = self.p_slider(x, y, w, "Kontur kalınlığı", Sl::SubOutline);
        }
        let cur = self.st.num("altyazi_renk", 0.0) as usize;
        let c = self.g.theme.text;
        self.g.text("Renk", r(x, y, 80.0, 28.0), TS, c);
        for (i, col) in COLORS.iter().enumerate() {
            let cx = x + w - 14.0 - (COLORS.len() - 1 - i) as f32 * 32.0;
            self.g.circle(cx, y + 14.0, 10.5, C::hex(*col));
            self.g.ring(r(cx - 11.0, y + 3.0, 22.0, 22.0), 11.0, BLACK.a(0.25), 1.0);
            if i == cur {
                let a = self.g.theme.accent;
                self.g.ring(r(cx - 14.0, y, 28.0, 28.0), 14.0, a, 2.0);
            }
            self.hot(r(cx - 14.0, y, 28.0, 28.0), Act::Set("altyazi_renk", i as i32), "");
        }
        y += 38.0;
        y = self.p_toggle(x, y, w, "Koyu arka plan kutusu", boxed, Act::Set("altyazi_kutu", !boxed as i32));
        let bold = self.st.num("altyazi_kalin", 0.0) > 0.0;
        y = self.p_toggle(x, y, w, "Kalın yazı", bold, Act::Set("altyazi_kalin", !bold as i32));
        let force = self.st.num("altyazi_zorla", 0.0) > 0.0;
        y = self.p_toggle(x, y, w, "Dosyanın kendi stilini yok say", force, Act::Set("altyazi_zorla", !force as i32));
        y = self.p_title(x, y, w, "Yazı tipi");
        let f = self.st.num("altyazi_yazi", 0.0) as usize;
        let v: Vec<Btn> = FONTS.iter().enumerate().map(|(i, n)| bo(*n, Act::Set("altyazi_yazi", i as i32), f == i)).collect();
        y = self.p_btns(x, y, w, &v);
        y = self.p_title(x, y, w, "Karakter kodlaması");
        let f = self.st.num("altyazi_kod", 0.0) as usize;
        let v: Vec<Btn> = PAGES.iter().enumerate().map(|(i, n)| bo(n.0, Act::Set("altyazi_kod", i as i32), f == i)).collect();
        y = self.p_btns(x, y, w, &v);
        self.p_note(x, y, w, "Türkçe harfler bozuk görünüyorsa 1254'ü seçip altyazıyı yeniden ekleyin.")
    }
    /// Seçilebilir kaliteler: HLS yayınlarında ana listeden, dosyalarda görüntü parçalarından.
    fn qualities(&self) -> Vec<(String, Act, bool)> {
        if self.p.variants.len() > 1 {
            let mut v = vec![("Otomatik (en yüksek)".to_string(), Act::Rate(0), self.p.rate == 0)];
            v.extend(self.p.variants.iter().map(|q| {
                let mut s = if q.h > 0 { format!("{}p", q.h) } else { String::new() };
                if q.fps > 30 {
                    s += &q.fps.to_string();
                }
                if !s.is_empty() {
                    s += "  ·  ";
                }
                (s + &fmt_rate(q.rate), Act::Rate(q.rate), self.p.rate == q.rate)
            }));
            return v;
        }
        let mut t: Vec<_> = self.p.tracks("video").into_iter().filter(|t| !t.cover).collect();
        if t.len() < 2 {
            return vec![];
        }
        t.sort_by_key(|t| std::cmp::Reverse((t.h, t.rate)));
        t.iter().map(|q| (q.label.clone(), Act::Track("vid", q.id), q.on)).collect()
    }
    fn picture_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y - 6.0;
        let v = self.qualities();
        if !v.is_empty() {
            y = self.p_title(x, y, w, "Yayın kalitesi");
            for (l, a, on) in v {
                self.tbtn(r(x, y, w, 28.0), &l, a, on, false);
                y += 32.0;
            }
        }
        y = self.p_title(x, y, w, "Görüntü işleme");
        let q = self.st.num("isleme", 1.0) as usize;
        let s: Vec<Btn> = RENDER.iter().enumerate().map(|(i, n)| bo(*n, Act::Set("isleme", i as i32), q == i)).collect();
        self.seg(r(x, y, w, 30.0), &s);
        y = self.p_note(x, y + 38.0, w, ["Pil tasarrufu ve eski bilgisayarlar için.", "Keskin ölçekleme, düşük güç.", "En keskin büyütme ve renk bantlarını giderme. Ekran kartını daha çok kullanır."][q.min(2)]);
        let on = |s: &Self, k: &str, d: f64| s.st.num(k, d) > 0.0;
        let (h, d, bd) = (on(self, "donanim", 1.0), on(self, "tarama", 0.0), on(self, "bant", 0.0));
        y = self.p_toggle(x, y, w, "Ekran kartıyla çöz", h, Act::Set("donanim", !h as i32));
        y = self.p_toggle(x, y, w, "Taramalı görüntüyü düzelt", d, Act::Set("tarama", !d as i32));
        y = self.p_toggle(x, y, w, "Renk bantlarını gider", bd, Act::Set("bant", !bd as i32));
        for (l, s) in [("Parlaklık", Sl::VBright), ("Kontrast", Sl::VContrast), ("Doygunluk", Sl::VSat), ("Gama", Sl::VGamma)] {
            y = self.p_slider(x, y, w, l, s);
        }
        let a = self.p.tracks("audio");
        y = self.p_title(x, y, w, "Ses");
        for q in &a {
            self.tbtn(r(x, y, w, 28.0), &q.label, Act::Track("aid", q.id), q.on, false);
            y += 32.0;
        }
        y = self.p_slider(x, y + 4.0, w, "Ses gecikmesi", Sl::AudioDelay);
        let e = on(self, "ses_esitle", 0.0);
        y = self.p_toggle(x, y, w, "Ses düzeyini dengele (gece modu)", e, Act::Set("ses_esitle", !e as i32));
        let n = on(self, "siradaki", 1.0);
        self.p_toggle(x, y, w, "Bitince sıradakine geç", n, Act::Set("siradaki", !n as i32))
    }
    fn tools_media(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let vid = self.p.has_video();
        let mut y = y - 6.0;
        if vid {
            y = self.p_title(x, y, w, "Kare");
            y = self.p_btns(x, y, w, &[b("Kareyi kaydet", Act::Shot), b("‹ Kare", Act::Step(-1)), b("Kare ›", Act::Step(1)), b("90° döndür", Act::VRot)]);
        }
        y = self.p_title(x, y, w, "Aralık");
        let (a, z) = self.p.ab;
        let s = |v: Option<f64>| v.map_or("—".into(), |v| format!("{}.{:02}", fmt_time(v), (v.fract() * 100.0) as i32));
        y = self.p_btns(x, y, w, &[bo(format!("A  {}", s(a)), Act::AbSet(0), a.is_some()), bo(format!("B  {}", s(z)), Act::AbSet(1), z.is_some()), b("Temizle", Act::AbSet(2))]);
        let ab = a.is_some() && z.is_some();
        y = self.p_note(x, y, w, if ab { "Seçili aralık tekrarlanıyor. Aşağıdaki işlemler yalnızca bu aralığa uygulanır." } else { "Oynatırken A ve B ile başlangıcı ve sonu işaretleyin." });
        if vid {
            y = self.p_title(x, y, w, "Kes ve dönüştür");
            if ab {
                y = self.p_btns(x, y, w, &[b("Kayıpsız kes (anında)", Act::Conv(Conv::Lossless, 0, 0))]);
                y = self.p_note(x, y, w, "Yeniden kodlanmaz; başlangıç en yakın anahtar kareye denk gelir.");
            }
            y = self.p_btns(x, y, w, &[b("GIF yap…", Act::Conv(Conv::Gif, 0, 0)), b("Yalnız sesi al (MP3)…", Act::Conv(Conv::Mp3, 0, 0))]);
            y = self.p_title(x, y, w, "MP4 olarak kaydet");
            let h = self.p.int("dheight");
            let mut v = vec![b(format!("Özgün ölçü, {}", fmt_rate(if h > 1200 { 24_000_000 } else if h > 800 { 10_000_000 } else { 5_000_000 })), Act::Conv(Conv::Mp4, 0, if h > 1200 { 24000 } else if h > 800 { 10000 } else { 5000 }))];
            for (p, k) in [(1080, 8000), (720, 4500), (480, 2000)] {
                if h > p {
                    v.push(b(format!("{p}p, {}", fmt_rate(k * 1000)), Act::Conv(Conv::Mp4, p as i32, k as i32)));
                }
            }
            y = self.p_btns(x, y, w, &v);
        } else {
            y = self.p_btns(x, y, w, &[b("MP3'e çevir…", Act::Conv(Conv::Mp3, 0, 0))]);
        }
        y = self.p_title(x, y, w, "Liste");
        self.p_btns(x, y, w, &[b("M3U8 olarak kaydet…", Act::SaveList), b("Kopyala", Act::Copy), b("Birlikte aç…", Act::Tool(Tool::OpenWith))])
    }

    // ---------------------------------------------------------------- menüler
    pub fn menu_items(&self, m: Menu) -> Vec<MI> {
        let img = !self.video;
        match m {
            Menu::Context if self.screen == Screen::Home => {
                let mut v = vec![mi(icons::PLAY, "Aç", "", Act::CardOpen)];
                if self.can_forget() {
                    v.push(mi(icons::REMOVE, "Listeden çıkar", "Del", Act::Forget));
                }
                v
            }
            Menu::More | Menu::Context => {
                let url = self.item().is_some_and(|i| i.url);
                let mut v = vec![];
                if m == Menu::More {
                    v.push(mi(icons::OPEN, "Dosya aç…", "Ctrl+O", Act::Open));
                    v.push(mi(icons::GLOBE, "Adres aç…", "Ctrl+U", Act::OpenUrl));
                    v.push(sep());
                }
                v.push(mi(icons::COPY, if url { "Adresi kopyala" } else { "Kopyala" }, "Ctrl+C", Act::Copy));
                if !url {
                    v.push(mi(icons::FOLDER, "Klasörde göster", "", Act::Tool(Tool::Reveal)));
                    v.push(mi(icons::APP, "Birlikte aç…", "", Act::Tool(Tool::OpenWith)));
                }
                v.push(sep());
                if img {
                    v.push(mi(icons::ROTATE, "Sağa döndür", "R", Act::Rot(1)));
                    v.push(mi(icons::CROP, "Kırp…", "C", Act::Crop));
                    v.push(mi(icons::TUNE, "Düzenle ve dışa aktar", "E", Act::Panel(Tab::Edit)));
                    v.push(mi(icons::PICK, "Renk seçici", "P", Act::Tool(Tool::Pick)));
                    v.push(mi(icons::DESKTOP, "Duvar kâğıdı yap", "", Act::Tool(Tool::Wallpaper)));
                    v.push(mi(icons::PRINT, "Yazdır…", "Ctrl+P", Act::Tool(Tool::Print)));
                    v.push(mi(icons::SLIDES, "Slayt gösterisi", "F5", Act::Slideshow));
                } else {
                    v.push(mi(icons::CAMERA, "Kareyi kaydet", "P", Act::Shot));
                    v.push(mi(icons::MUSIC, "Ses parçası", "", Act::Menu(Menu::Audio)));
                    if !self.p.v.get("chapter-list").map_or(&[][..], |l| l.list()).is_empty() {
                        v.push(mi(icons::LIST, "Bölümler", "", Act::Menu(Menu::Chapters)));
                    }
                }
                v.push(mi(icons::TOOLS, "Araçlar", "T", Act::Panel(Tab::Tools)));
                v.push(mi(icons::FULL, "Tam ekran", "F", Act::Full));
                if m == Menu::More {
                    v.push(sep());
                    v.push(mi(icons::SORT, "Sıralama", "", Act::Menu(Menu::Sort)));
                    if img {
                        v.push(MI { on: self.strip, ..mi(icons::GRID, if self.strip { "Film şeridini gizle" } else { "Film şeridini göster" }, "B", Act::StripBar) });
                    }
                    let t = self.st.num("tema", 0.0) as u8;
                    v.push(mi(icons::PALETTE, ["Tema: Sistem", "Tema: Açık", "Tema: Koyu"][t.min(2) as usize], "", Act::Theme((t + 1) % 3)));
                    let mac = self.mac();
                    v.push(mi(icons::APP, if mac { "Pencere düğmeleri: Solda" } else { "Pencere düğmeleri: Sağda" }, "", Act::Set("dugme_solda", !mac as i32)));
                    v.push(mi(icons::GEAR, "Ayarlar", "Ctrl+,", Act::Settings));
                    v.push(mi(icons::KEYS, "Klavye kısayolları", "F1", Act::Help));
                }
                if img && !url {
                    v.push(sep());
                    v.push(mi(icons::TRASH, "Çöp kutusuna taşı", "Del", Act::Delete));
                }
                v
            }
            Menu::Quality => {
                let mut v: Vec<MI> = self.qualities().into_iter().map(|(l, a, on)| mon(l, a, on)).collect();
                if !v.is_empty() {
                    v.push(sep());
                }
                let q = self.st.num("isleme", 1.0) as usize;
                v.extend(RENDER.iter().enumerate().map(|(i, n)| mon(format!("Görüntü işleme: {n}"), Act::Set("isleme", i as i32), q == i)));
                v.push(sep());
                let rate = self.p.int("video-bitrate");
                v.push(mi(icons::INFO, if rate > 0 { format!("Şu anki bit hızı: {}", fmt_rate(rate)) } else { "Bit hızı ayrıntıları".into() }, "I", Act::Panel(Tab::Info)));
                v.push(mi(icons::TUNE, "Tüm görüntü ayarları", "E", Act::Panel(Tab::Picture)));
                v
            }
            Menu::Subs => {
                let t = self.p.tracks("sub");
                let mut v = vec![mon("Kapalı", Act::Track("sid", 0), !t.iter().any(|t| t.on && !t.second))];
                v.extend(t.iter().map(|q| mon(q.label.clone(), Act::Track("sid", q.id), q.on && !q.second)));
                v.push(sep());
                v.push(mi(icons::OPEN, "Dosyadan ekle…", "", Act::SubLoad));
                v.push(mi(icons::GEAR, "Altyazı ayarları", "S", Act::Panel(Tab::Subs)));
                v
            }
            Menu::Audio => {
                let t = self.p.tracks("audio");
                if t.is_empty() {
                    return vec![mi("", "Ses parçası yok", "", Act::CloseMenu)];
                }
                t.iter().map(|q| mon(q.label.clone(), Act::Track("aid", q.id), q.on)).collect()
            }
            Menu::Speed => [25, 50, 75, 100, 125, 150, 200, 300].iter().map(|s| mon(if *s == 100 { "Normal".into() } else { format!("{}×", fmt_num(*s as f64 / 100.0, 2)) }, Act::Speed(*s), (self.p.num("speed") * 100.0).round() as i32 == *s)).collect(),
            Menu::Chapters => {
                let cur = self.p.int("chapter");
                self.p.v.get("chapter-list").map_or(&[][..], |l| l.list()).iter().enumerate().take(24).map(|(i, c)| mon(format!("{}   {}", fmt_time(c.get("time").num()), c.get("title").str()), Act::Chapter(i as i64), cur == i as i64)).collect()
            }
            Menu::Sort => [("Ada göre", Sort::Name), ("Tarihe göre (yeni önce)", Sort::Date), ("Boyuta göre (büyük önce)", Sort::Size)].into_iter().map(|(l, s)| mon(l, Act::SortBy(s), self.sort == s)).collect(),
        }
    }
    pub fn menu_key(&mut self, vk: u16) {
        let Some((m, ..)) = self.menu else { return };
        let v = self.menu_items(m);
        let ok = |i: i32| v.get(i as usize).is_some_and(|x| x.act != Act::Block);
        if vk == 0x0D {
            if ok(self.menu_sel) {
                let a = v[self.menu_sel as usize].act.clone();
                self.act(a);
            }
            return;
        }
        let d = if vk == 0x28 { 1 } else { -1 };
        for _ in 0..v.len() {
            self.menu_sel = (self.menu_sel + d).rem_euclid(v.len() as i32);
            if ok(self.menu_sel) {
                break;
            }
        }
    }
    /// Yazısı çok olan yüzeyler için daha yoğun cam: canlı zeminde de okunur.
    fn dense(&mut self, a: R, rad: f32) {
        self.g.panel(a, rad, 1.0, true);
        let c = self.g.theme.glass_solid;
        self.g.round(a, rad, c.fade(0.62));
    }
    fn paint_menu(&mut self) {
        let Some((m, mx, my)) = self.menu else { return };
        let items = self.menu_items(m);
        let (w, h) = self.g.size();
        self.hot(r(0.0, 0.0, w, h), Act::CloseMenu, "");
        let mut mw = 180f32;
        for i in &items {
            mw = mw.max(self.g.measure(&i.label, T, 420.0).0 + 62.0 + if i.key.is_empty() { 0.0 } else { self.g.measure(i.key, TS, 200.0).0 + 24.0 });
        }
        // Alçak pencerede satırlar sıklaşır, menü taşmaz.
        let seps = items.iter().filter(|i| i.act == Act::Block).count() as f32;
        let rh = ((h - 28.0 - seps * 9.0) / (items.len() as f32 - seps).max(1.0)).clamp(18.0, 30.0);
        let hs: Vec<f32> = items.iter().map(|i| if i.act == Act::Block { 9.0 } else { rh }).collect();
        let mh = hs.iter().sum::<f32>() + 12.0;
        // Düğmeden açılanlar düğmenin altına/üstüne, sağ tık imlecin yanına.
        let ctx = m == Menu::Context;
        let top = my < h / 2.0;
        let x = if ctx { mx } else { mx - mw / 2.0 }.clamp(8.0, (w - mw - 8.0).max(8.0));
        let y = if ctx { my } else if top { TOP + 4.0 } else { my - mh - 26.0 }.clamp(8.0, (h - mh - 8.0).max(8.0));
        let a = r(x, y, mw, mh);
        self.dense(a, 13.0);
        self.hot(a, Act::Block, "");
        let mut cy = a.y + 6.0;
        for (i, (it, ih)) in items.iter().zip(hs).enumerate() {
            let c = r(a.x + 6.0, cy, mw - 12.0, ih);
            cy += ih;
            if it.act == Act::Block {
                let l = self.g.theme.line;
                self.g.rect(r(c.x + 8.0, c.cy(), c.w - 16.0, 1.0), l);
                continue;
            }
            let hv = c.has(self.mouse) || self.menu_sel == i as i32;
            let (t, d, ac) = (self.g.theme.text, self.g.theme.dim, self.g.theme.accent);
            if hv {
                self.g.round(c, 8.0, ac);
            }
            let (t, d) = if hv { (WHITE, WHITE.a(0.75)) } else { (t, d) };
            self.g.text(it.icon, r(c.x + 6.0, c.y, 24.0, c.h), Ts::icon(16.0), if hv { WHITE } else if it.on { ac } else { d });
            self.g.text(&it.label, r(c.x + 36.0, c.y, c.w - 44.0, c.h), T, t);
            self.g.text(it.key, r(c.x, c.y, c.w - 10.0, c.h), TS.r(), d);
            self.hot(c, it.act.clone(), "");
        }
    }

    // ---------------------------------------------------------------- üst katmanlar
    fn overlays(&mut self) {
        let (w, h) = self.g.size();
        self.paint_menu();
        // süren işler
        let jobs: Vec<(String, f32)> = self.jobs.iter().map(|j| (j.title.clone(), j.p)).collect();
        let mut y = TOP + 14.0;
        for (t, p) in jobs {
            let a = r(w / 2.0 - 140.0, y, 280.0, 46.0);
            self.g.panel(a, 13.0, 1.0, true);
            let c = self.g.theme.text;
            self.g.text(&if p >= 0.0 { format!("{t}  %{:.0}", p * 100.0) } else { t }, r(a.x + 16.0, a.y + 5.0, a.w - 32.0, 22.0), T, c);
            let bar = r(a.x + 16.0, a.y + 31.0, a.w - 32.0, 4.0);
            let (f, ac) = (self.g.theme.fill2, self.g.theme.accent);
            self.g.round(bar, 2.0, f);
            if p >= 0.0 {
                self.g.round(r(bar.x, bar.y, bar.w * p.clamp(0.0, 1.0), 4.0), 2.0, ac);
            } else {
                self.busy = true;
                let q = (Instant::now().duration_since(self.buffering).as_secs_f32() * 0.8).fract();
                let l = bar.w * 0.3;
                let x0 = (bar.x + (bar.w + l) * q - l).max(bar.x);
                let x1 = (bar.x + (bar.w + l) * q).min(bar.right());
                self.g.round(r(x0, bar.y, x1 - x0, 4.0), 2.0, ac);
            }
            y += 54.0;
        }
        // bildirim
        if let Some(t) = &self.toast {
            let (s, bad, file) = (t.text.clone(), t.bad, t.file.is_some());
            let left = t.until.saturating_duration_since(Instant::now()).as_secs_f32();
            let k = (left / 0.18).min(1.0);
            if left < 0.2 {
                self.busy = true;
            }
            let maxw = (w - 80.0).min(620.0);
            let tw = self.g.measure(&s, T, 2000.0).0.min(maxw - if bad { 40.0 } else { 16.0 });
            let bw = tw + 32.0 + if bad { 24.0 } else { 0.0 } + if file { 74.0 } else { 0.0 };
            let by = if self.screen == Screen::View && self.video && self.chrome > 0.3 { h - 164.0 } else if self.screen == Screen::View && (self.strip_on() || self.crop.is_some()) && self.chrome > 0.3 { h - STRIP - 64.0 } else { h - 62.0 };
            // Açık panelin ve animasyon çubuğunun üstüne binmez.
            let view = self.screen == Screen::View;
            let turned = !self.video && self.crop.is_none() && (self.v.rot != 0 || self.v.fh || self.v.fv);
            let by = if view && self.chrome > 0.3 && (turned || self.anim.as_ref().is_some_and(|a| a.frames.len() > 1)) { by - 50.0 } else { by };
            let room = w - if view { self.panel_a * (PANEL + 12.0) } else { 0.0 };
            let a = r(((room - bw) / 2.0).max(12.0), by, bw, 38.0);
            self.g.panel(a, 13.0, k, true);
            let mut x = a.x + 16.0;
            if bad {
                let d = self.g.theme.danger;
                self.g.text(icons::WARN, r(x - 2.0, a.y, 18.0, a.h), Ts::icon(16.0), d.fade(k));
                x += 24.0;
            }
            let c = self.g.theme.text;
            self.g.text(&s, r(x, a.y, tw + 2.0, a.h), T, c.fade(k));
            if file {
                let b = r(a.right() - 72.0, a.y + 5.0, 66.0, 28.0);
                self.tbtn(b, "Göster", Act::ShowFile, false, false);
            }
        }
        self.tooltip();
        if self.help {
            self.paint_help();
        }
        if self.url.is_some() {
            self.paint_url();
        }
    }
    fn tooltip(&mut self) {
        if self.menu.is_some() || self.press.is_some() || self.hover.is_none() || self.hover_at.elapsed() < Duration::from_millis(550) {
            return;
        }
        let Some((a, tip)) = self.hit(self.mouse).filter(|h| Some(&h.act) == self.hover.as_ref() && !h.tip.is_empty()).map(|h| (h.r, h.tip.clone())) else { return };
        let (w, h) = self.g.size();
        let tw = self.g.measure(&tip, TS, 420.0).0 + 18.0;
        let y = if a.bottom() + 34.0 < h && a.y < h * 0.6 { a.bottom() + 6.0 } else { a.y - 32.0 };
        let b = r((a.cx() - tw / 2.0).clamp(6.0, (w - tw - 6.0).max(6.0)), y, tw, 26.0);
        self.g.panel(b, 8.0, 1.0, true);
        let c = self.g.theme.text;
        self.g.text(&tip, b, TS.c(), c);
    }
    fn paint_url(&mut self) {
        let (w, h) = self.g.size();
        self.g.rect(r(0.0, 0.0, w, h), BLACK.a(0.38));
        self.hot(r(0.0, 0.0, w, h), Act::UrlCancel, "");
        let bw = 520f32.min(w - 32.0);
        let a = r((w - bw) / 2.0, h * 0.30, bw, 178.0);
        self.dense(a, 18.0);
        self.hot(a, Act::Block, "");
        let (t, d) = (self.g.theme.text, self.g.theme.dim);
        let (head, sub, hint, go) = match self.ask_for {
            Ask::Url => ("Ağ yayını ya da liste aç", "M3U, M3U8, PLS, XSPF listeleri; HLS, DASH, RTSP, UDP yayınları".to_string(), "https://…", "Aç"),
            Ask::Password => ("PDF parolası", "Parola kaydedilmez, Better kapanınca unutulur.".into(), "Parola", "Aç"),
            Ask::Page => ("Sayfaya git", format!("1 ile {} arasında", self.pages()), "Sayfa numarası", "Git"),
        };
        self.g.text(head, r(a.x + 22.0, a.y + 16.0, bw - 44.0, 26.0), Ts::new(16.0, 600), t);
        self.g.text(&sub, r(a.x + 22.0, a.y + 42.0, bw - 44.0, 20.0), TS, d);
        let mut f = self.url.clone().unwrap();
        if self.ask_for == Ask::Password {
            f.text = "•".repeat(f.text.chars().count());
        }
        self.field(r(a.x + 22.0, a.y + 74.0, bw - 44.0, 36.0), &f, hint, true);
        self.tbtn(r(a.right() - 122.0, a.y + 126.0, 100.0, 32.0), go, Act::UrlGo, false, true);
        self.tbtn(r(a.right() - 212.0, a.y + 126.0, 82.0, 32.0), "Vazgeç", Act::UrlCancel, false, false);
    }
    pub fn field(&mut self, a: R, f: &Field, hint: &str, focus: bool) {
        let (t, d, fl, ac) = (self.g.theme.text, self.g.theme.dim, self.g.theme.fill, self.g.theme.accent);
        self.g.round(a, 9.0, fl);
        if focus {
            self.g.ring(a, 9.0, ac, 2.0);
        }
        let st = Ts::new(13.5, 400);
        let inner = r(a.x + 11.0, a.y, a.w - 22.0, a.h);
        self.g.clip(inner);
        if f.text.is_empty() {
            self.g.text(hint, inner, st, d);
        }
        let head: String = f.text.chars().take(f.caret).collect();
        let cx = self.g.measure(&head, st, 1e5).0;
        let off = (cx - inner.w + 4.0).max(0.0);
        let full = self.g.measure(&f.text, st, 1e5).0;
        if f.all && focus {
            self.g.round(r(inner.x - 2.0, a.y + 8.0, full.min(inner.w) + 4.0, a.h - 16.0), 3.0, ac.a(0.35));
        }
        self.g.text(&f.text, r(inner.x - off, a.y, full + 20.0, a.h), st, t);
        let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() / 500 % 2 == 0;
        if focus && !f.all && blink {
            self.g.rect(r(inner.x + cx - off, a.y + 9.0, 1.5, a.h - 18.0), ac);
        }
        self.g.unclip();
    }
    fn paint_help(&mut self) {
        let (w, h) = self.g.size();
        self.g.rect(r(0.0, 0.0, w, h), BLACK.a(0.45));
        self.hot(r(0.0, 0.0, w, h), Act::Help, "");
        let mut cols: [(&str, &[(&str, &str)]); 3] = [
            ("Genel", &[("Ctrl+O", "Dosya aç"), ("Ctrl+U", "Adres ya da liste aç"), ("Ctrl+H", "Medya merkezi"), ("Ctrl+,", "Ayarlar"), ("G", "Tümünü göster"), ("F / F11", "Tam ekran"), ("I", "Bilgi"), ("T", "Türe özel araçlar"), ("Ctrl+C", "Kopyala"), ("Ctrl+Shift+C", "Yolu kopyala"), ("PgUp / PgDn", "Önceki / sonraki"), ("Esc", "Geri")]),
            ("Fotoğraf", &[("← →", "Gezin"), ("+ −", "Yakınlaştır"), ("0", "Sığdır"), ("1", "Gerçek boyut"), ("R", "Döndür"), ("H / V", "Aynala"), ("C", "Kırp"), ("E", "Düzenle"), ("P", "Renk seçici"), ("F5", "Slayt gösterisi"), (", .", "Animasyon karesi"), ("Del", "Çöp kutusu")]),
            ("Video", &[("Boşluk", "Oynat / duraklat"), ("← →", "5 saniye"), ("Shift+← →", "1 dakika"), ("↑ ↓", "Ses"), ("M", "Sesi kapat"), ("[ ]", "Hız"), (", .", "Kare kare"), ("A / B", "Aralık işaretle"), ("L", "Tekrarla"), ("S", "Altyazı ayarları"), ("Z / X", "Altyazıyı kaydır"), ("P", "Kareyi kaydet")]),
        ];
        if self.doc() {
            cols[1] = ("PDF", &[("Tekerlek / ↑ ↓", "Sayfayı kaydır"), ("Boşluk", "Bir ekran aşağı"), ("← / →", "Önceki / sonraki sayfa"), ("Home / End", "İlk / son sayfa"), ("Ctrl+G", "Sayfaya git"), ("W", "Genişliğe sığdır"), ("Ctrl+← / →", "Önceki / sonraki dosya")]);
        }
        let bw = 780f32.min(w - 24.0);
        let a = r((w - bw) / 2.0, ((h - 400.0) / 2.0).max(10.0), bw, 400.0);
        self.dense(a, 18.0);
        let cw = (bw - 48.0) / 3.0;
        let (t, d, f) = (self.g.theme.text, self.g.theme.dim, self.g.theme.fill2);
        for (i, (n, rows)) in cols.iter().enumerate() {
            let x = a.x + 24.0 + cw * i as f32;
            self.g.text(n, r(x, a.y + 18.0, cw, 24.0), Ts::new(15.0, 600), t);
            for (j, (key, l)) in rows.iter().enumerate() {
                let y = a.y + 52.0 + 27.0 * j as f32;
                let kw = self.g.measure(key, Ts::new(11.0, 600), 200.0).0 + 14.0;
                self.g.round(r(x, y, kw, 21.0), 5.0, f);
                self.g.text(key, r(x, y, kw, 21.0), Ts::new(11.0, 600).c(), t);
                self.g.text(l, r(x + kw.max(62.0) + 8.0, y, cw - kw.max(62.0) - 16.0, 21.0), TS, d);
            }
        }
    }
}
