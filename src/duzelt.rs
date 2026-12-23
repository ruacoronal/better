//! Fotoğraf düzeltmeleri. Ekrandaki ön izleme ile dışa aktarma aynı kodu kullanır.
//! Sıra: gizleme → leke/kırmızı göz → gürültü → ton → keskinlik → ufuk ve kırpma.
//! Konumlar özgün görüntüye oranlıdır (0–1); süzgeçlerin yarıçapı görüntü boyuyla ölçeklenir.
use crate::cizim::Paint;
use crate::decode::{Pix, Res};
use crate::export::Adjust;
use crate::isaret::{Mark, Shape, Water};
use crate::sinir::zeroed;
use crate::util::par_rows;

/// Ufuk açısı (derece, saat yönü artı) ve kırpma (x, y, en, boy).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Geo {
    pub angle: f32,
    pub crop: [f32; 4],
}
impl Default for Geo {
    fn default() -> Self {
        Geo { angle: 0.0, crop: [0.0, 0.0, 1.0, 1.0] }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    /// Uzun kenara oranlı yarıçap.
    pub r: f32,
    pub eye: bool,
}
/// Eğrinin 0, ¼, ½, ¾ ve 1'deki değerleri.
pub type Curve = [f32; 5];
pub const FLAT: Curve = [0.0, 0.25, 0.5, 0.75, 1.0];

/// Bir fotoğrafa yapılan her şey (yön dışında).
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub adj: Adjust,
    /// Ortak, kırmızı, yeşil, mavi.
    pub curves: [Curve; 4],
    pub geo: Geo,
    pub spots: Vec<Spot>,
    pub marks: Vec<Mark>,
    pub water: Option<Water>,
    /// Serbest çizim (cizim.rs); işaretlerin altında kalır.
    pub paint: Paint,
}
impl Default for Look {
    fn default() -> Self {
        Look { adj: Adjust::default(), curves: [FLAT; 4], geo: Geo::default(), spots: vec![], marks: vec![], water: None, paint: Paint::default() }
    }
}
impl Look {
    pub fn is_zero(&self) -> bool {
        *self == Look::default()
    }
    pub fn hides(&self) -> bool {
        self.marks.iter().any(|m| m.shape.hides())
    }
    /// Yalnız renk matrisi yeterli mi? Öyleyse ekran kartı işi anında yapar.
    pub fn simple(&self) -> bool {
        self.adj.flat() && self.curves == [FLAT; 4] && self.geo == Geo::default() && self.spots.is_empty() && !self.hides()
    }
    /// Başka fotoğraflara taşınabilen kısım.
    pub fn portable(&self) -> Look {
        Look { adj: self.adj, curves: self.curves, water: self.water.clone(), ..Look::default() }
    }
}

// ---------------------------------------------------------------- konum dönüşümleri

/// Özgün görüntüdeki orandan ekrandaki (ufku düzeltilmiş, kırpılmış, çevrilmiş) orana.
pub fn to_view(g: &Geo, nat: (f32, f32), turn: (u8, bool, bool), p: (f32, f32)) -> (f32, f32) {
    let (s, c) = g.angle.to_radians().sin_cos();
    let (dx, dy) = ((p.0 - 0.5) * nat.0, (p.1 - 0.5) * nat.1);
    let (fx, fy) = ((dx * c - dy * s) / nat.0 + 0.5, (dx * s + dy * c) / nat.1 + 0.5);
    let (u, v) = ((fx - g.crop[0]) / g.crop[2], (fy - g.crop[1]) / g.crop[3]);
    let (x, y) = match turn.0 & 3 {
        1 => (1.0 - v, u),
        2 => (1.0 - u, 1.0 - v),
        3 => (v, 1.0 - u),
        _ => (u, v),
    };
    (if turn.1 { 1.0 - x } else { x }, if turn.2 { 1.0 - y } else { y })
}
/// Yalnız yön: ekrandaki orandan döndürülmemiş orana.
pub fn unturn(turn: (u8, bool, bool), p: (f32, f32)) -> (f32, f32) {
    let (x, y) = (if turn.1 { 1.0 - p.0 } else { p.0 }, if turn.2 { 1.0 - p.1 } else { p.1 });
    match turn.0 & 3 {
        1 => (y, 1.0 - x),
        2 => (1.0 - x, 1.0 - y),
        3 => (1.0 - y, x),
        _ => (x, y),
    }
}
/// `to_view`un tersi.
pub fn from_view(g: &Geo, nat: (f32, f32), turn: (u8, bool, bool), p: (f32, f32)) -> (f32, f32) {
    let (u, v) = unturn(turn, p);
    back(g, nat, (g.crop[0] + u * g.crop[2], g.crop[1] + v * g.crop[3]))
}
/// Ufku düzeltilmiş çerçevedeki orandan özgün görüntüdeki orana.
fn back(g: &Geo, nat: (f32, f32), f: (f32, f32)) -> (f32, f32) {
    let (s, c) = g.angle.to_radians().sin_cos();
    let (dx, dy) = ((f.0 - 0.5) * nat.0, (f.1 - 0.5) * nat.1);
    ((dx * c + dy * s) / nat.0 + 0.5, (-dx * s + dy * c) / nat.1 + 0.5)
}
/// Kırpma alanının dört köşesi de görüntünün içinde mi?
pub fn fits(g: &Geo, nat: (f32, f32)) -> bool {
    let [x, y, w, h] = g.crop;
    let e = 0.0005;
    w > 0.0 && h > 0.0 && [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].iter().all(|p| {
        let q = back(g, nat, *p);
        q.0 >= -e && q.1 >= -e && q.0 <= 1.0 + e && q.1 <= 1.0 + e
    })
}
/// Açı değişince boş köşe kalmasın diye alanı ortasından küçültür.
pub fn fit_inside(g: &Geo, nat: (f32, f32)) -> Geo {
    if fits(g, nat) {
        return *g;
    }
    let [x, y, w, h] = g.crop;
    let (mut cx, mut cy) = (x + w / 2.0, y + h / 2.0);
    let at = |cx: f32, cy: f32, k: f32| Geo { angle: g.angle, crop: [cx - w * k / 2.0, cy - h * k / 2.0, w * k, h * k] };
    // Orta nokta dışarıda kaldıysa görüntünün ortasına doğru çekilir.
    for _ in 0..40 {
        if fits(&at(cx, cy, 0.1), nat) {
            break;
        }
        (cx, cy) = (cx + (0.5 - cx) * 0.15, cy + (0.5 - cy) * 0.15);
    }
    let (mut lo, mut hi) = (0.02f32, 1.0f32);
    for _ in 0..24 {
        let k = (lo + hi) / 2.0;
        if fits(&at(cx, cy, k), nat) { lo = k } else { hi = k }
    }
    at(cx, cy, lo)
}

// ---------------------------------------------------------------- işleme

/// Bütün düzeltmeleri uygular; işaretlerin yazı ve çizgileri burada değil, `isaret::stamp`te basılır.
pub fn render(mut p: Pix, l: &Look) -> Res<Pix> {
    for m in l.marks.iter().filter(|m| m.shape.hides()) {
        hide(&mut p, m);
    }
    for s in &l.spots {
        if s.eye { red_eye(&mut p, s) } else { heal(&mut p, s) }
    }
    if l.adj.noise > 0.0 {
        p = denoise(p, l.adj.noise)?;
    }
    crate::sinir::check()?;
    if l.adj.flat_tone() && l.curves == [FLAT; 4] {
        if !l.adj.is_zero() {
            crate::export::apply(&mut p, &l.adj.matrix());
        }
    } else {
        tone(&mut p, &l.adj, &l.curves);
    }
    if l.adj.sharp > 0.0 {
        p = sharpen(p, l.adj.sharp)?;
    }
    crate::sinir::check()?;
    if l.geo != Geo::default() {
        p = straighten(&p, &l.geo)?;
    }
    Ok(p)
}
/// Eğri değerlerinden geçen, taşmayan (monoton) ara değer.
pub fn curve_at(c: &Curve, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    let t = x - i as f32;
    let d = |k: usize| c[k + 1] - c[k];
    let slope = |k: usize| -> f32 {
        if k == 0 { return d(0) }
        if k == 4 { return d(3) }
        let (a, b) = (d(k - 1), d(k));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    };
    let (m0, m1) = (slope(i), slope(i + 1));
    let (t2, t3) = (t * t, t * t * t);
    ((2.0 * t3 - 3.0 * t2 + 1.0) * c[i] + (t3 - 2.0 * t2 + t) * m0 + (3.0 * t2 - 2.0 * t3) * c[i + 1] + (t3 - t2) * m1).clamp(0.0, 1.0)
}
/// Gölge ve ışık: siyah ile beyaz yerinde kalır, ara tonlar sıra bozmadan kayar.
pub fn lift(l: f32, shadows: f32, lights: f32) -> f32 {
    let f = |x: f32, k: f32| {
        let w = (1.0 - x) * (1.0 - x);
        if k >= 0.0 { x + k * 0.6 * (x.sqrt() - x) * w } else { x - k * 0.75 * (x * x - x) * w }
    };
    let l = f(l.clamp(0.0, 1.0), shadows);
    1.0 - f(1.0 - l, -lights)
}
const N: usize = 1024;
fn tone(p: &mut Pix, a: &Adjust, curves: &[Curve; 4]) {
    let m = a.matrix();
    // Parlaklığa göre kazanç; renk tonu korunur.
    let gain: Vec<f32> = (0..=N).map(|i| {
        let l = i as f32 / N as f32;
        if l < 0.002 { 1.0 } else { (lift(l, a.shadows, a.lights) / l).min(4.0) }
    }).collect();
    let lut: Vec<Vec<f32>> = (1..4).map(|k| (0..=N).map(|i| curve_at(&curves[k], curve_at(&curves[0], i as f32 / N as f32)) * 255.0).collect()).collect();
    par_rows(&mut p.data, p.w as usize * 4, |_, r| {
        for c in r.chunks_exact_mut(4) {
            let al = c[3] as f32;
            if al == 0.0 {
                continue;
            }
            let k = 1.0 / al;
            let (b, g, rr) = (c[0] as f32 * k, c[1] as f32 * k, c[2] as f32 * k);
            let mut v = [0f32; 3];
            for (o, q) in v.iter_mut().enumerate() {
                *q = (rr * m[o] + g * m[4 + o] + b * m[8 + o] + m[16 + o]).clamp(0.0, 1.0);
            }
            let l = v[0] * 0.2126 + v[1] * 0.7152 + v[2] * 0.0722;
            let q = gain[(l * N as f32) as usize];
            for (o, at) in [(0usize, 2usize), (1, 1), (2, 0)] {
                let x = lut[o][((v[o] * q).min(1.0) * N as f32) as usize];
                c[at] = (x * al / 255.0 + 0.5) as u8;
            }
        }
    });
}
/// Süzgeç birimi: uzun kenarı 2400 piksel olan görüntüde 1.
fn unit(p: &Pix) -> f32 {
    p.w.max(p.h) as f32 / 2400.0
}
fn sharpen(p: Pix, k: f32) -> Res<Pix> {
    let u = unit(&p);
    let (s, amt) = ((u.round() as usize).max(1), k * 2.2 * u.min(1.0));
    let (w, h) = (p.w as usize, p.h as usize);
    let y_at = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        p.data[i] as i32 * 29 + p.data[i + 1] as i32 * 150 + p.data[i + 2] as i32 * 77
    };
    let mut out = zeroed(p.data.len() as u64)?;
    par_rows(&mut out, w * 4, |y, row| {
        let (a, b) = (y.saturating_sub(s), (y + s).min(h - 1));
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let (l, r) = (x.saturating_sub(s), (x + s).min(w - 1));
            let me = y_at(x, y);
            let sum = y_at(l, a) + y_at(r, a) + y_at(l, b) + y_at(r, b) + 2 * (y_at(x, a) + y_at(x, b) + y_at(l, y) + y_at(r, y)) + 4 * me;
            let e = (me as f32 - sum as f32 / 16.0) / 256.0;
            // Küçük farklar gürültüdür, büyütülmez.
            let e = if e.abs() < 1.0 { 0.0 } else { (e - e.signum()) * amt };
            let i = (y * w + x) * 4;
            let al = p.data[i + 3];
            for q in 0..3 {
                d[q] = (p.data[i + q] as f32 + e + 0.5).clamp(0.0, al as f32) as u8;
            }
            d[3] = al;
        }
    });
    Ok(Pix { data: out, ..p })
}
/// Kenarları koruyan yumuşatma: yalnız birbirine yakın renkler ortalanır.
fn denoise(p: Pix, k: f32) -> Res<Pix> {
    let u = unit(&p);
    let s = (u.round() as i32).max(1);
    let sig = (4.0 + 26.0 * k) * u.clamp(0.35, 1.0);
    let wt: Vec<u32> = (0..768).map(|d| ((-(d as f32 / 3.0).powi(2) / (2.0 * sig * sig)).exp() * 256.0) as u32).collect();
    let (w, h) = (p.w as i32, p.h as i32);
    const G: [u32; 3] = [4, 3, 1];
    let mut out = zeroed(p.data.len() as u64)?;
    par_rows(&mut out, w as usize * 4, |y, row| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let i = (y * w as usize + x) * 4;
            let c = [p.data[i] as i32, p.data[i + 1] as i32, p.data[i + 2] as i32];
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for dy in -2..=2i32 {
                let yy = (y as i32 + dy * s).clamp(0, h - 1) as usize * w as usize;
                for dx in -2..=2i32 {
                    let j = (yy + (x as i32 + dx * s).clamp(0, w - 1) as usize) * 4;
                    let q = [p.data[j] as i32, p.data[j + 1] as i32, p.data[j + 2] as i32];
                    let e = (q[0] - c[0]).abs() + (q[1] - c[1]).abs() + (q[2] - c[2]).abs();
                    let g = wt[e as usize] * G[dx.unsigned_abs() as usize] * G[dy.unsigned_abs() as usize];
                    for o in 0..3 {
                        sum[o] += q[o] as u32 * g;
                    }
                    n += g;
                }
            }
            for o in 0..3 {
                d[o] = ((sum[o] + n / 2) / n.max(1)).min(p.data[i + 3] as u32) as u8;
            }
            d[3] = p.data[i + 3];
        }
    });
    Ok(Pix { data: out, ..p })
}
fn straighten(p: &Pix, g: &Geo) -> Res<Pix> {
    let (pw, ph) = (p.w as f32, p.h as f32);
    let [cx, cy, cw, ch] = g.crop;
    if g.angle == 0.0 {
        return Ok(crate::export::crop(p, (cx * pw).round() as u32, (cy * ph).round() as u32, (cw * pw).round() as u32, (ch * ph).round() as u32));
    }
    let (w, h) = (((cw * pw).round() as u32).max(1), ((ch * ph).round() as u32).max(1));
    let mut out = zeroed(w as u64 * h as u64 * 4)?;
    let (s, c) = g.angle.to_radians().sin_cos();
    let cub = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
    };
    par_rows(&mut out, w as usize * 4, |y, row| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let (fx, fy) = (cx * pw + x as f32 + 0.5 - pw / 2.0, cy * ph + y as f32 + 0.5 - ph / 2.0);
            let (sx, sy) = (fx * c + fy * s + pw / 2.0 - 0.5, -fx * s + fy * c + ph / 2.0 - 0.5);
            let (ix, iy) = (sx.floor(), sy.floor());
            let (kx, ky) = (cub(sx - ix), cub(sy - iy));
            let mut v = [0f32; 4];
            for (j, a) in ky.iter().enumerate() {
                let yy = (iy as i32 + j as i32 - 1).clamp(0, p.h as i32 - 1) as usize * p.w as usize;
                for (i, b) in kx.iter().enumerate() {
                    let q = (yy + (ix as i32 + i as i32 - 1).clamp(0, p.w as i32 - 1) as usize) * 4;
                    for o in 0..4 {
                        v[o] += p.data[q + o] as f32 * a * b;
                    }
                }
            }
            let al = (v[3] + 0.5).clamp(0.0, 255.0);
            for o in 0..3 {
                d[o] = (v[o] + 0.5).clamp(0.0, al) as u8;
            }
            d[3] = al as u8;
        }
    });
    Ok(Pix { w, h, data: out, opaque: p.opaque })
}

// ---------------------------------------------------------------- gizleme

fn px(p: &Pix, x: i32, y: i32) -> [f32; 4] {
    let i = (y.clamp(0, p.h as i32 - 1) as usize * p.w as usize + x.clamp(0, p.w as i32 - 1) as usize) * 4;
    [p.data[i] as f32, p.data[i + 1] as f32, p.data[i + 2] as f32, p.data[i + 3] as f32]
}
/// Alanı örter. Yeni renkler yalnız alanın DIŞINDAKİ piksellerden üretilir: içeriden hiçbir bilgi
/// kalmadığı için sonuçtan geriye gidilemez.
fn hide(p: &mut Pix, m: &Mark) {
    let (w, h) = (p.w as i32, p.h as i32);
    let (ax, bx) = (m.a.0.min(m.b.0) * w as f32, m.a.0.max(m.b.0) * w as f32);
    let (ay, by) = (m.a.1.min(m.b.1) * h as f32, m.a.1.max(m.b.1) * h as f32);
    let (x0, y0, x1, y1) = ((ax.floor() as i32 - 1).clamp(0, w), (ay.floor() as i32 - 1).clamp(0, h), (bx.ceil() as i32 + 1).clamp(0, w), (by.ceil() as i32 + 1).clamp(0, h));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (rw, rh) = (x1 - x0, y1 - y0);
    let cell = (rw.min(rh) / 7).max(w.max(h) / 160).max(3);
    // Kenar boyunca her karelik parçanın dışarıdaki ortalaması.
    let side = |horiz: bool, first: i32, len: i32| -> Vec<Option<[f32; 4]>> {
        let end = if horiz { h } else { w };
        (0..=len / cell).map(|i| {
            if first < 0 || first >= end {
                return None;
            }
            let (mut s, mut n) = ([0f32; 4], 0f32);
            for t in (i * cell - cell / 2)..(i * cell + cell + cell / 2) {
                let t = t.clamp(0, len - 1);
                let c = if horiz { px(p, x0 + t, first) } else { px(p, first, y0 + t) };
                (0..4).for_each(|k| s[k] += c[k]);
                n += 1.0;
            }
            Some(s.map(|v| v / n))
        }).collect()
    };
    let (top, bot) = (side(true, y0 - 1, rw), side(true, y1, rw));
    let (lef, rig) = (side(false, x0 - 1, rh), side(false, x1, rh));
    let solid = m.rgb();
    let at = |v: &[Option<[f32; 4]>], t: f32| -> Option<[f32; 4]> {
        let t = (t / cell as f32 - 0.5).clamp(0.0, v.len() as f32 - 1.0);
        let i = t as usize;
        let (a, b) = (v[i]?, v[(i + 1).min(v.len() - 1)]?);
        Some(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (t - i as f32)))
    };
    let mix = |x: f32, y: f32| -> [f32; 4] {
        let (mut s, mut n) = ([0f32; 4], 0f32);
        for (c, d) in [(at(&top, x), y), (at(&bot, x), rh as f32 - y), (at(&lef, y), x), (at(&rig, y), rw as f32 - x)] {
            if let Some(c) = c {
                let q = 1.0 / (d + cell as f32 * 0.5).powf(1.5);
                (0..4).for_each(|k| s[k] += c[k] * q);
                n += q;
            }
        }
        if n == 0.0 { [128.0, 128.0, 128.0, 255.0] } else { s.map(|v| v / n) }
    };
    let (stride, shape) = (p.w as usize * 4, m.shape);
    par_rows(&mut p.data[y0 as usize * stride..y1 as usize * stride], stride, |y, row| {
        for x in 0..rw {
            let c = match shape {
                Shape::Solid => [solid.2 * 255.0, solid.1 * 255.0, solid.0 * 255.0, 255.0],
                Shape::Blur => mix(x as f32 + 0.5, y as f32 + 0.5),
                _ => {
                    let (i, j) = (x / cell, y as i32 / cell);
                    let c = mix((i * cell + cell / 2) as f32, (j * cell + cell / 2) as f32);
                    // Yere bağlı sabit titreşim: karelerin belli olması için, içerikle ilgisi yok.
                    let q = 1.0 + (((i * 7919 + j * 104_729) as u32).wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0 * 0.3 - 0.15;
                    [c[0] * q, c[1] * q, c[2] * q, c[3]]
                }
            };
            let i = (x0 + x) as usize * 4;
            let al = c[3].clamp(0.0, 255.0);
            for k in 0..3 {
                row[i + k] = c[k].clamp(0.0, al) as u8;
            }
            row[i + 3] = al as u8;
        }
    });
}

// ---------------------------------------------------------------- rötuş

fn circle(p: &Pix, s: &Spot) -> (f32, f32, f32) {
    (s.x * p.w as f32, s.y * p.h as f32, (s.r * p.w.max(p.h) as f32).max(1.5))
}
/// Lekeyi, çevresi en çok benzeyen komşu parçayla kapatır; renk farkı kenardan içeri yayılır.
fn heal(p: &mut Pix, s: &Spot) {
    let (cx, cy, r) = circle(p, s);
    const K: usize = 32;
    let ring: Vec<(f32, f32)> = (0..K).map(|i| {
        let (s, c) = (i as f32 / K as f32 * std::f32::consts::TAU).sin_cos();
        (c * (r + 1.5), s * (r + 1.5))
    }).collect();
    let get = |x: f32, y: f32| px(p, x as i32, y as i32);
    let mine: Vec<[f32; 4]> = ring.iter().map(|q| get(cx + q.0, cy + q.1)).collect();
    let (w, h) = (p.w as f32, p.h as f32);
    let mut best: Option<(f32, f32, f32)> = None;
    for dist in [2.4f32, 3.2, 4.4] {
        for i in 0..16 {
            let (sn, cs) = (i as f32 / 16.0 * std::f32::consts::TAU).sin_cos();
            let (ox, oy) = (cs * r * dist, sn * r * dist);
            let (nx, ny) = (cx + ox, cy + oy);
            if nx - r < 1.0 || ny - r < 1.0 || nx + r > w - 2.0 || ny + r > h - 2.0 {
                continue;
            }
            let d: Vec<[f32; 3]> = ring.iter().zip(&mine).map(|(q, m)| {
                let c = get(nx + q.0, ny + q.1);
                [c[0] - m[0], c[1] - m[1], c[2] - m[2]]
            }).collect();
            let mean: [f32; 3] = std::array::from_fn(|k| d.iter().map(|e| e[k]).sum::<f32>() / K as f32);
            // Düz renk farkı sonradan kapanır; doku farkı daha ağır sayılır.
            let e: f32 = d.iter().map(|e| (0..3).map(|k| (e[k] - mean[k]).powi(2)).sum::<f32>()).sum::<f32>() + mean.iter().map(|m| m * m).sum::<f32>() * K as f32 * 0.25;
            // Parçanın içinde başka bir leke ya da kenar varsa seçilmesin.
            let inner: f32 = (0..8).map(|j| {
                let c = get(nx + ring[j * 4].0 * 0.45, ny + ring[j * 4].1 * 0.45);
                (0..3).map(|k| (c[k] - mine[j * 4][k] - mean[k]).powi(2)).sum::<f32>()
            }).sum::<f32>() * 2.0;
            if best.is_none_or(|b| e + inner < b.0) {
                best = Some((e + inner, ox, oy));
            }
        }
    }
    let diff: Vec<[f32; 3]> = ring.iter().zip(&mine).map(|(q, m)| {
        let c = best.map_or([0.0; 4], |b| get(cx + b.1 + q.0, cy + b.2 + q.1));
        [m[0] - c[0], m[1] - c[1], m[2] - c[2]]
    }).collect();
    let mut put = vec![];
    for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
        for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt() / r;
            if d > 1.0 || x < 0 || y < 0 || x >= p.w as i32 || y >= p.h as i32 {
                continue;
            }
            let (mut s, mut n) = ([0f32; 3], 0f32);
            for (q, e) in ring.iter().zip(&diff) {
                let g = 1.0 / ((q.0 - dx).powi(2) + (q.1 - dy).powi(2)).max(0.25);
                (0..3).for_each(|k| s[k] += e[k] * g);
                n += g;
            }
            let c = best.map_or([0.0; 4], |b| px(p, (x as f32 + b.1) as i32, (y as f32 + b.2) as i32));
            let old = px(p, x, y);
            let t = ((1.0 - d) * 6.0).min(1.0);
            let v: [u8; 3] = std::array::from_fn(|k| (old[k] + (c[k] + s[k] / n - old[k]) * t + 0.5).clamp(0.0, old[3]) as u8);
            put.push(((y as usize * p.w as usize + x as usize) * 4, v));
        }
    }
    for (i, v) in put {
        p.data[i..i + 3].copy_from_slice(&v);
    }
}
fn red_eye(p: &mut Pix, s: &Spot) {
    let (cx, cy, r) = circle(p, s);
    for y in ((cy - r) as i32).max(0)..=((cy + r) as i32).min(p.h as i32 - 1) {
        for x in ((cx - r) as i32).max(0)..=((cx + r) as i32).min(p.w as i32 - 1) {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
            if d > 1.0 {
                continue;
            }
            let c = px(p, x, y);
            let gb = (c[0] + c[1]) / 2.0;
            // Yalnız belirgin kırmızı değişir: göz akı, parıltı ve ten korunur.
            let red = ((c[2] - c[0].max(c[1]) * 1.35) / 40.0).clamp(0.0, 1.0) * ((1.0 - d) * 5.0).min(1.0);
            let i = (y as usize * p.w as usize + x as usize) * 4;
            for (k, v) in [(2, gb * 0.75), (1, c[1] * 0.75), (0, c[0] * 0.75)] {
                p.data[i + k] = (c[k] + (v - c[k]) * red + 0.5) as u8;
            }
        }
    }
}
/// Verilen (ya da ortalama) rengi griye getiren sıcaklık ve ton.
pub fn balance(c: [f32; 3]) -> (f32, f32) {
    let [r, g, b] = c.map(|v| v.max(1.0));
    let (kt, ki) = (crate::export::K_TEMP, crate::export::K_TINT);
    let t = ((b - r) / (kt * (b + r))).clamp(-1.0, 1.0);
    let want = (r * (1.0 + kt * t) + b * (1.0 - kt * t)) / 2.0;
    (t, ((1.0 - want / g) / ki).clamp(-1.0, 1.0))
}
/// Çok parlak ve çok koyu pikseller dışında ortalama renk (R, G, B).
pub fn mean(p: &Pix) -> [f32; 3] {
    let step = (p.data.len() / 4 / 200_000).max(1) * 4;
    let (mut s, mut n) = ([0f64; 3], 0f64);
    for i in (0..p.data.len()).step_by(step) {
        let c = &p.data[i..i + 4];
        let (hi, lo) = (c[..3].iter().max().unwrap(), c[..3].iter().min().unwrap());
        if c[3] == 255 && *hi < 250 && *lo > 8 {
            (0..3).for_each(|k| s[k] += c[2 - k] as f64);
            n += 1.0;
        }
    }
    if n == 0.0 { [128.0; 3] } else { s.map(|v| (v / n) as f32) }
}

// ---------------------------------------------------------------- metin biçimi (hazır ayarlar)

impl Look {
    pub fn to_text(&self) -> String {
        let a = &self.adj;
        let mut s: Vec<String> = [("poz", a.exposure), ("kon", a.contrast), ("doy", a.saturation), ("sic", a.temp), ("ton", a.tint), ("gol", a.shadows), ("isi", a.lights), ("kes", a.sharp), ("gur", a.noise)].iter().filter(|v| v.1 != 0.0).map(|v| format!("{}={:.4}", v.0, v.1)).collect();
        for (i, c) in self.curves.iter().enumerate().filter(|c| *c.1 != FLAT) {
            s.push(format!("e{i}={}", c.map(|v| format!("{v:.4}")).join(",")));
        }
        if let Some(w) = &self.water {
            s.push(format!("fil={},{},{:.4},{:.4},{}", w.at, w.color, w.size, w.alpha, w.text.replace('%', "%25").replace(';', "%3B").replace(['\t', '\n', '\r'], " ")));
        }
        s.join(";")
    }
    /// Tanınmayan parça varsa `None`: yarım bir hazır ayar sessizce uygulanmaz.
    pub fn from_text(s: &str) -> Option<Look> {
        let mut l = Look::default();
        for part in s.split(';').filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=')?;
            let num = |v: &str| v.parse::<f32>().ok().filter(|x| x.is_finite());
            let one = |lo: f32| num(v).map(|x| x.clamp(lo, 1.0));
            match k {
                "poz" => l.adj.exposure = num(v)?.clamp(-2.0, 2.0),
                "kon" => l.adj.contrast = one(-1.0)?,
                "doy" => l.adj.saturation = one(-1.0)?,
                "sic" => l.adj.temp = one(-1.0)?,
                "ton" => l.adj.tint = one(-1.0)?,
                "gol" => l.adj.shadows = one(-1.0)?,
                "isi" => l.adj.lights = one(-1.0)?,
                "kes" => l.adj.sharp = one(0.0)?,
                "gur" => l.adj.noise = one(0.0)?,
                "e0" | "e1" | "e2" | "e3" => {
                    let q: Vec<f32> = v.split(',').map(|x| num(x).map(|x| x.clamp(0.0, 1.0))).collect::<Option<_>>()?;
                    l.curves[(k.as_bytes()[1] - b'0') as usize] = q.try_into().ok()?;
                }
                "fil" => {
                    let q: Vec<&str> = v.splitn(5, ',').collect();
                    if q.len() != 5 {
                        return None;
                    }
                    l.water = Some(Water { at: q[0].parse::<u8>().ok()?.min(8), color: q[1].parse::<u8>().ok()?.min(7), size: num(q[2])?.clamp(0.0, 1.0), alpha: num(q[3])?.clamp(0.0, 1.0), text: q[4].replace("%3B", ";").replace("%25", "%") });
                }
                _ => return None,
            }
        }
        Some(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Pix {
        let mut d = vec![];
        for y in 0..h {
            for x in 0..w {
                let c = f(x, y);
                d.extend([c[2], c[1], c[0], 255]);
            }
        }
        Pix { w, h, data: d, opaque: true }
    }
    fn at(p: &Pix, x: u32, y: u32) -> [i32; 3] {
        let i = ((y * p.w + x) * 4) as usize;
        [p.data[i + 2] as i32, p.data[i + 1] as i32, p.data[i] as i32]
    }
    fn mark(shape: Shape) -> Mark {
        Mark { shape, a: (0.3, 0.3), b: (0.7, 0.6), color: 0, size: 0.5, text: String::new(), n: 0 }
    }
    /// Gizlenen alanın içi ne olursa olsun çıktı aynıdır: geri getirilecek bilgi yoktur.
    #[test]
    fn hidden_area_leaves_no_trace() {
        for shape in [Shape::Pixel, Shape::Blur, Shape::Solid] {
            // Bütün düzeltmeler açıkken de: komşu pikselden sızıntı olmamalı.
            let l = Look { adj: Adjust { sharp: 1.0, noise: 1.0, shadows: 0.5, contrast: 0.3, ..Default::default() }, marks: vec![mark(shape)], spots: vec![Spot { x: 0.28, y: 0.45, r: 0.04, eye: false }], geo: Geo { angle: 2.0, crop: [0.1, 0.1, 0.8, 0.8] }, ..Default::default() };
            let out: Vec<Pix> = [0u8, 255, 90].iter().map(|v| render(flat(200, 120, |x, y| {
                if (60..140).contains(&x) && (36..72).contains(&y) { [*v ^ (x * 7) as u8, *v, v.wrapping_mul(y as u8)] } else { [(x % 200) as u8, (y * 2) as u8, 80] }
            }), &l).unwrap()).collect();
            assert!(out[0].data == out[1].data && out[1].data == out[2].data, "{shape:?}");
        }
    }
    #[test]
    fn hiding_works_at_the_edges_and_for_whole_images() {
        for (a, b) in [((-0.2, -0.2), (0.5, 0.5)), ((0.0, 0.0), (1.0, 1.0)), ((0.9, 0.9), (0.2, 1.4)), ((0.5, 0.5), (0.5, 0.5)), ((2.0, 2.0), (3.0, 3.0))] {
            for shape in [Shape::Pixel, Shape::Blur, Shape::Solid] {
                let mut p = flat(17, 9, |x, y| [x as u8, y as u8, 9]);
                hide(&mut p, &Mark { a, b, ..mark(shape) });
                assert_eq!(p.data.len(), 17 * 9 * 4);
            }
        }
    }
    #[test]
    fn view_mapping_is_reversible() {
        for rot in 0..4u8 {
            for (fh, fv) in [(false, false), (true, false), (false, true), (true, true)] {
                let g = Geo { angle: 7.5, crop: [0.2, 0.15, 0.5, 0.6] };
                for p in [(0.3, 0.4), (0.62, 0.55), (0.0, 1.0)] {
                    let q = from_view(&g, (300.0, 200.0), (rot, fh, fv), to_view(&g, (300.0, 200.0), (rot, fh, fv), p));
                    assert!((q.0 - p.0).abs() < 1e-4 && (q.1 - p.1).abs() < 1e-4, "{rot} {fh} {fv}");
                }
            }
        }
    }
    /// Konum hesabı ile piksellerin gerçekten gittiği yer aynı olmalı.
    #[test]
    fn mapping_follows_the_pixels() {
        for rot in 0..4u8 {
            for (fh, fv) in [(false, false), (true, false), (false, true)] {
                let g = Geo { angle: 12.0, crop: [0.25, 0.2, 0.55, 0.55] };
                let (sx, sy) = (190u32, 95u32);
                let p = flat(320, 200, |x, y| if x.abs_diff(sx) < 4 && y.abs_diff(sy) < 4 { [255, 0, 0] } else { [0, 0, 40] });
                let o = crate::export::transform(render(p, &Look { geo: g, ..Default::default() }).unwrap(), rot, fh, fv).unwrap();
                let (u, v) = to_view(&g, (320.0, 200.0), (rot, fh, fv), ((sx as f32 + 0.5) / 320.0, (sy as f32 + 0.5) / 200.0));
                let c = at(&o, (u * o.w as f32) as u32, (v * o.h as f32) as u32);
                assert!(c[0] > 200, "{rot} {fh} {fv} {c:?}");
            }
        }
    }
    #[test]
    fn straightened_crop_never_shows_empty_corners() {
        for ang in [-45.0f32, -10.0, 0.5, 30.0] {
            for crop in [[0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.3, 0.3], [0.8, 0.1, 0.2, 0.9]] {
                for nat in [(300.0, 200.0), (100.0, 400.0)] {
                    let g = fit_inside(&Geo { angle: ang, crop }, nat);
                    assert!(fits(&g, nat) && g.crop[2] > 0.01, "{ang} {crop:?} {g:?}");
                    // En-boy oranı korunur
                    assert!((g.crop[2] / g.crop[3] - crop[2] / crop[3]).abs() < 0.01);
                }
            }
        }
    }
    #[test]
    fn tones_keep_their_order() {
        for s in [-1.0f32, -0.5, 0.0, 0.6, 1.0] {
            for h in [-1.0f32, 0.0, 1.0] {
                let v: Vec<f32> = (0..=200).map(|i| lift(i as f32 / 200.0, s, h)).collect();
                assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-5), "{s} {h}");
                assert!(v[0].abs() < 1e-5 && (v[200] - 1.0).abs() < 1e-5);
            }
        }
        for c in [FLAT, [0.0, 0.1, 0.5, 0.9, 1.0], [0.2, 0.2, 0.8, 0.8, 1.0], [1.0, 0.75, 0.5, 0.25, 0.0]] {
            for (i, want) in c.iter().enumerate() {
                assert!((curve_at(&c, i as f32 / 4.0) - want).abs() < 1e-5);
            }
        }
        assert!((0..=100).all(|i| (curve_at(&FLAT, i as f32 / 100.0) - i as f32 / 100.0).abs() < 1e-5));
        // Gölge açılınca koyu ton aydınlanır, parlak ton yerinde kalır
        assert!(lift(0.1, 1.0, 0.0) > 0.18 && (lift(0.95, 1.0, 0.0) - 0.95).abs() < 0.01);
        assert!(lift(0.9, 0.0, -1.0) < 0.83 && (lift(0.05, 0.0, -1.0) - 0.05).abs() < 0.01);
    }
    #[test]
    fn noise_goes_edges_stay() {
        let n = |x: u32, y: u32| ((x * 7919 + y * 104_729 + 1).wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(1_597_334_677) >> 16) as i32 % 21 - 10;
        let p = flat(2400, 80, |x, y| { let v = (if x < 60 { 60 } else { 190 } + n(x, y)) as u8; [v, v, v] });
        let dev = |p: &Pix| (10..50).flat_map(|x| (10..70).map(move |y| (x, y))).map(|(x, y)| (at(p, x, y)[0] - 60).abs()).sum::<i32>();
        let before = dev(&p);
        let o = denoise(p, 1.0).unwrap();
        assert!(dev(&o) * 2 < before, "{} {before}", dev(&o));
        assert!(at(&o, 57, 40)[0] < 80 && at(&o, 62, 40)[0] > 170);
        let o = render(flat(2400, 60, |x, _| if x < 60 { [80; 3] } else { [160; 3] }), &Look { adj: Adjust { sharp: 1.0, ..Default::default() }, ..Default::default() }).unwrap();
        assert!(at(&o, 59, 30)[0] < 70 && at(&o, 60, 30)[0] > 170 && at(&o, 20, 30)[0] == 80);
    }
    #[test]
    fn spot_blends_into_its_surroundings() {
        // Eğimli zemin üstünde koyu leke
        let bg = |x: u32, y: u32| [100 + x as u8 / 2, 120 + y as u8 / 2, 90];
        let mut p = flat(200, 160, |x, y| if x.abs_diff(100).pow(2) + y.abs_diff(80).pow(2) < 64 { [10, 10, 10] } else { bg(x, y) });
        heal(&mut p, &Spot { x: 0.5, y: 0.5, r: 12.0 / 200.0, eye: false });
        for (x, y) in [(100, 80), (96, 78), (105, 84), (100, 73)] {
            let (c, w) = (at(&p, x, y), bg(x, y));
            assert!((0..3).all(|k| (c[k] - w[k] as i32).abs() <= 6), "{c:?} {w:?}");
        }
        // Köşedeki leke de taşma olmadan işlenir
        heal(&mut p, &Spot { x: 0.0, y: 1.0, r: 0.3, eye: false });
        red_eye(&mut p, &Spot { x: 1.0, y: 0.0, r: 0.3, eye: true });
    }
    #[test]
    fn red_eye_only_touches_red() {
        let mut p = flat(60, 60, |x, _| if x < 30 { [200, 40, 40] } else { [210, 170, 150] });
        red_eye(&mut p, &Spot { x: 0.5, y: 0.5, r: 0.4, eye: true });
        let (a, b) = (at(&p, 24, 30), at(&p, 36, 30));
        assert!(a[0] < 60 && b == [210, 170, 150], "{a:?} {b:?}");
    }
    #[test]
    fn white_balance_makes_the_chosen_point_grey() {
        for c in [[150.0, 128.0, 110.0], [110.0, 120.0, 150.0], [128.0, 150.0, 128.0], [120.0; 3]] {
            let (temp, tint) = balance(c);
            let o = render(flat(4, 4, |_, _| c.map(|v| v as u8)), &Look { adj: Adjust { temp, tint, ..Default::default() }, ..Default::default() }).unwrap();
            let q = at(&o, 1, 1);
            assert!(q.iter().max().unwrap() - q.iter().min().unwrap() <= 3, "{c:?} {q:?}");
        }
    }
    #[test]
    fn preset_text_round_trips() {
        let mut l = Look { adj: Adjust { exposure: 0.5, noise: 0.25, tint: -0.5, ..Default::default() }, water: Some(Water { at: 8, color: 1, size: 0.25, alpha: 0.5, text: "© Ayşe; %3B, 2026".into() }), ..Default::default() };
        l.curves[2][1] = 0.4;
        assert_eq!(Look::from_text(&l.to_text()), Some(l.clone()));
        assert_eq!(Look::from_text(""), Some(Look::default()));
        for bad in ["poz=abc", "xyz=1", "e1=0,1", "poz", "fil=1,2", "poz=NaN"] {
            assert_eq!(Look::from_text(bad), None, "{bad}");
        }
        l.spots.push(Spot { x: 0.1, y: 0.1, r: 0.1, eye: false });
        l.geo.angle = 4.0;
        l.marks.push(mark(Shape::Blur));
        assert!(l.portable().spots.is_empty() && l.portable().geo == Geo::default() && !l.portable().hides());
    }
}
