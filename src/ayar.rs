//! Medya merkezinin Ayarlar sayfası: cam kartlar, fare, klavye ve oyun koluyla gezilir.
use crate::app::*;
use crate::gfx::*;
use crate::icons;
use crate::ui::{b, bo, ease, Btn, RENDER};

/// Kenar çubuğundaki sırası.
pub const TAB: usize = 5;
const CARDS: usize = 5;
const PAD: f32 = 20.0;

impl App {
    fn on(&self, k: &str, d: f64) -> bool {
        self.st.num(k, d) > 0.0
    }
    fn set_seg(&mut self, x: f32, y: f32, w: f32, l: &str, v: &[Btn]) -> f32 {
        let c = self.g.theme.text;
        let sw = (w * 0.62).min(82.0 * v.len() as f32 + 4.0);
        self.g.text(l, r(x, y, w - sw - 8.0, 30.0), Ts::new(12.0, 400), c);
        self.seg(r(x + w - sw, y, sw, 30.0), v);
        y + 40.0
    }
    fn set_card(&mut self, i: usize, x: f32, y: f32, w: f32) -> f32 {
        let (icon, title, hue) = [
            (icons::PALETTE, "Görünüm", (0x5e8bffu32, 0x3a5bffu32)),
            (icons::FOLDER, "Kitaplık", (0xffb04c, 0xff7a1a)),
            (icons::PLAY, "Oynatma", (0x4cd9a0, 0x12a874)),
            (icons::CC, "Altyazı", (0xb86bff, 0x7d3cff)),
            (icons::APP, "Better ve Windows", (0x9a9aa6, 0x6b6b78)),
        ][i];
        let s = r(x, y, 28.0, 28.0);
        self.g.fade_r(s, 7.5, C::hex(hue.0), C::hex(hue.1));
        self.g.text(icon, s, Ts::fill(16.0), WHITE);
        let c = self.g.theme.text;
        self.g.text(title, r(x + 38.0, y, w - 38.0, 28.0), Ts::new(15.0, 700), c);
        let mut y = y + 42.0;
        match i {
            0 => {
                let t = self.st.num("tema", 0.0) as u8;
                let v: Vec<Btn> = ["Sistem", "Açık", "Koyu"].iter().enumerate().map(|(i, n)| bo(*n, Act::Theme(i as u8), t == i as u8)).collect();
                y = self.set_seg(x, y, w, "Tema", &v);
                let m = self.mac();
                y = self.set_seg(x, y, w, "Pencere düğmeleri", &[bo("Solda", Act::Set("dugme_solda", 1), m), bo("Sağda", Act::Set("dugme_solda", 0), !m)]);
                let s = self.strip;
                self.p_toggle(x, y, w, "Fotoğraflarda film şeridi", s, Act::StripBar)
            }
            1 => {
                let l = &self.home.lib;
                let n = if self.home.scanning { "Klasörler taranıyor…".to_string() } else { format!("{} fotoğraf, {} video, {} müzik, {} belge", l.photos.len(), l.videos.len(), l.music.len(), l.docs.len()) };
                y = self.p_note(x, y, w, &n);
                let (t, d) = (self.g.theme.text, self.g.theme.dim);
                let own = self.store.dirs.clone();
                for (j, p) in crate::library::roots().into_iter().map(|p| (None, p)).chain(own.into_iter().enumerate().map(|(j, p)| (Some(j), p))) {
                    let name = crate::util::file_name(&p);
                    let name = if name.is_empty() { p.display().to_string() } else { name };
                    self.g.text(icons::FOLDER, r(x, y, 22.0, 36.0), Ts::icon(17.0), d);
                    self.g.text(&name, r(x + 30.0, y + 1.0, w - 116.0, 18.0), Ts::new(12.5, 600), t);
                    self.g.text(&p.display().to_string(), r(x + 30.0, y + 18.0, w - 116.0, 15.0), Ts::new(11.0, 400), d);
                    match j {
                        Some(j) => self.tbtn(r(x + w - 76.0, y + 4.0, 76.0, 28.0), "Çıkar", Act::DropDir(j), false, false),
                        None => self.g.text("Windows", r(x + w - 76.0, y + 4.0, 76.0, 28.0), Ts::new(11.5, 400).r(), d),
                    }
                    y += 42.0;
                }
                y = self.p_btns(x, y + 2.0, w, &[b("Klasör ekle…", Act::AddFolder), b("Yeniden tara", Act::Rescan)]);
                let sure = self.home.sure;
                let l = if sure { "Emin misiniz? Geçmişi temizle" } else { "İzleme geçmişini temizle…" };
                self.p_btns(x, y, w, &[bo(l, Act::ClearSeen, sure)])
            }
            2 => {
                let q = self.st.num("isleme", 1.0) as usize;
                let v: Vec<Btn> = RENDER.iter().enumerate().map(|(i, n)| bo(*n, Act::Set("isleme", i as i32), q == i)).collect();
                y = self.set_seg(x, y, w, "Görüntü işleme", &v);
                for (l, k, d) in [("Ekran kartıyla çöz", "donanim", 1.0), ("Bitince sıradakine geç", "siradaki", 1.0), ("Ses düzeyini dengele (gece modu)", "ses_esitle", 0.0), ("Kanal logolarını indir", "logolar", 1.0)] {
                    let on = self.on(k, d);
                    y = self.p_toggle(x, y, w, l, on, Act::Set(k, !on as i32));
                }
                let s = self.st.num("slayt", 4.0) as i32;
                let v: Vec<Btn> = [2, 4, 8, 15].iter().map(|n| bo(format!("{n} sn"), Act::Set("slayt", *n), s == *n)).collect();
                self.set_seg(x, y + 6.0, w, "Slayt süresi", &v)
            }
            3 => self.subs_look(x, y - 10.0, w),
            _ => {
                y = self.p_note(x, y, w, "Fotoğraf ve videoların çift tıklayınca Better'da açılması için Windows'ta varsayılan uygulama olarak seçin.");
                y = self.p_btns(x, y, w, &[b("Varsayılan uygulama yap…", Act::Register), b("Klavye kısayolları", Act::Help)]);
                self.p_note(x, y + 2.0, w, concat!("Sürüm ", env!("CARGO_PKG_VERSION")))
            }
        }
    }
    pub fn paint_settings(&mut self, left: f32, top: f32, vw: f32, side: f32) {
        let (w, h) = self.g.size();
        let gap = 18.0;
        let cols: &[&[usize]] = if vw >= 700.0 { &[&[0, 1, 4], &[3, 2]] } else { &[&[0, 1, 2, 3, 4]] };
        let cw = ((vw - gap * (cols.len() - 1) as f32) / cols.len() as f32).min(540.0);
        if self.home.set_h.len() != CARDS {
            self.home.set_h = vec![0.0; CARDS];
        }
        let n0 = self.hot.len();
        self.g.clip(r(side + 12.0, top, w - side - 12.0, h - top));
        let mut low = 0f32;
        for (ci, col) in cols.iter().enumerate() {
            let x = left + (cw + gap) * ci as f32;
            let mut y = top + 6.0 - self.home.sy;
            for &i in col.iter() {
                // Kartın boyu içeriğinden çıkar; ilk karede bilinmez, ikinci karede yerine oturur.
                let old = self.home.set_h[i];
                if old > 0.0 {
                    self.g.panel(r(x, y, cw, old), 20.0, 1.0, true);
                }
                let new = self.set_card(i, x + PAD, y + PAD, cw - PAD * 2.0) - y + PAD - 6.0;
                if (new - old).abs() > 0.5 {
                    self.home.set_h[i] = new;
                    self.busy = true;
                }
                y += new + gap;
            }
            low = low.max(y + self.home.sy);
        }
        // Klavye odağı kaydırmadan bağımsız koordinatlarda tutulur.
        let sy = self.home.sy;
        self.home.ctl = self.hot[n0..].iter().filter(|q| !matches!(q.act, Act::SlReset(_))).map(|q| (r(q.r.x, q.r.y + sy, q.r.w, q.r.h), q.act.clone())).collect();
        if self.home.set_m != self.mouse {
            self.home.set_m = self.mouse;
            self.home.keyed = false;
        }
        if self.home.keyed && !self.home.on_tabs {
            self.home.focus.0 = self.home.focus.0.min(self.home.ctl.len().saturating_sub(1));
            if let Some((a, _)) = self.home.ctl.get(self.home.focus.0) {
                let a = r(a.x, a.y - sy, a.w, a.h).inset(-3.0);
                self.g.ring(a, 10.0, self.halo(0.95), 2.0);
            }
        }
        self.g.unclip();
        for q in &mut self.hot[n0..] {
            let t = q.r.y.max(top);
            q.r.h = (q.r.bottom() - t).max(0.0);
            q.r.y = t;
        }
        self.home.max_by = (low - h).max(0.0);
        self.home.tby = self.home.tby.clamp(0.0, self.home.max_by);
        let (to, dt) = (self.home.tby, self.dt);
        if ease(&mut self.home.sy, to, dt, 14.0) {
            self.busy = true;
        }
    }
    /// Ok tuşlarıyla en yakın denetime geçer; kaydırıcıda sağ ve sol değeri değiştirir.
    pub fn settings_key(&mut self, vk: u16) {
        let f = self.home.focus.0;
        let Some((a, act)) = self.home.ctl.get(f).cloned() else {
            self.home.on_tabs = vk == 0x25;
            return;
        };
        if matches!(vk, 0x0D | 0x20) {
            if !matches!(act, Act::Slide(_)) {
                self.act(act);
            }
            return;
        }
        if let (Act::Slide(s), 0x25 | 0x27) = (&act, vk) {
            let v = self.sl_get(*s).0;
            if vk == 0x27 || v > 0.001 {
                self.slide(*s, v + if vk == 0x27 { 0.04 } else { -0.04 }, true);
                return;
            }
        }
        let away = |p: f32, q: f32, c: f32, d: f32| (c - q).max(p - d).max(0.0);
        let cost = |c: &R| -> Option<f32> {
            let (main, side) = match vk {
                0x26 => (a.cy() - c.cy(), away(a.x, a.right(), c.x, c.right())),
                0x28 => (c.cy() - a.cy(), away(a.x, a.right(), c.x, c.right())),
                0x25 => (a.cx() - c.cx(), away(a.y, a.bottom(), c.y, c.bottom())),
                _ => (c.cx() - a.cx(), away(a.y, a.bottom(), c.y, c.bottom())),
            };
            // Sağa ve sola geçişte aynı satır, yukarı ve aşağıda aynı sütun öncelikli.
            (main > 6.0).then_some(main + side * 6.0)
        };
        let best = self.home.ctl.iter().enumerate().filter(|(i, _)| *i != f).filter_map(|(i, c)| cost(&c.0).map(|k| (i, k))).min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((i, _)) => {
                self.home.focus.0 = i;
                let (c, h) = (self.home.ctl[i].0, self.g.size().1);
                let t = self.home.tby;
                self.home.tby = t.min(c.y - 130.0).max(c.bottom() + 40.0 - h).clamp(0.0, self.home.max_by);
            }
            None if vk == 0x25 => self.home.on_tabs = true,
            None if vk == 0x26 => self.home.tby = 0.0,
            None => {}
        }
    }
}
