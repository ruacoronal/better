//! Fotoğraf üstüne serbest çizim: fırçalar, silgi ve katmanlar.
//! Çizgiler özgün görüntüye oranlı noktalar olarak saklanır; ekranda da dosyada da aynı işlev çizer.
use crate::decode::{Pix, Res};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub const TILE: i32 = 256;
pub const MAX_LAYERS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Nib {
    Pen,
    Pencil,
    Brush,
    High,
    Air,
    Neon,
    Erase,
}
impl Nib {
    pub const ALL: [Nib; 7] = [Nib::Pen, Nib::Pencil, Nib::Brush, Nib::High, Nib::Air, Nib::Neon, Nib::Erase];
    pub fn label(self) -> &'static str {
        use crate::dil::tr;
        match self {
            Nib::Pen => tr("Kalem", "Pen"),
            Nib::Pencil => tr("Kurşun kalem", "Pencil"),
            Nib::Brush => tr("Kaligrafi", "Calligraphy"),
            Nib::High => tr("Fosforlu", "Highlighter"),
            Nib::Air => tr("Püskürtme", "Airbrush"),
            Nib::Neon => tr("Neon", "Neon"),
            Nib::Erase => tr("Silgi", "Eraser"),
        }
    }
    /// Çizginin yarıçapının kaç katına kadar boya bıraktığı.
    fn reach(self) -> f32 {
        if self == Nib::Neon { 3.2 } else { 1.0 }
    }
    /// Basınç çizginin enini ne kadar değiştirir?
    fn width(self, p: f32) -> f32 {
        match self {
            Nib::Pen | Nib::Brush | Nib::Neon | Nib::Erase => 0.25 + 1.25 * p,
            Nib::Pencil => 0.7 + 0.5 * p,
            Nib::High | Nib::Air => 1.0,
        }
    }
    /// Basınç boyanın yoğunluğunu ne kadar değiştirir?
    fn flow(self, p: f32) -> f32 {
        match self {
            Nib::Pencil | Nib::Air => (0.25 + 1.25 * p).min(1.0),
            _ => 1.0,
        }
    }
}
/// Farede ve basınç bildirmeyen kalemde kullanılan değer; çizgi tam seçilen kalınlıkta çıkar.
pub const REST: f32 = 0.6;

#[derive(Clone, PartialEq, Debug)]
pub struct Stroke {
    pub nib: Nib,
    pub rgb: u32,
    /// Çap: özgün görüntünün uzun kenarının binde biri cinsinden.
    pub size: f32,
    pub alpha: f32,
    /// Konum (0–1, özgün görüntüye oranlı) ve basınç (0–1).
    pub pts: Vec<(f32, f32, f32)>,
    /// Şekillerin köşeleri yuvarlanmaz.
    pub sharp: bool,
}
#[derive(Clone, Debug)]
pub struct Layer {
    pub id: u32,
    pub alpha: f32,
    pub hide: bool,
    pub strokes: Vec<Arc<Stroke>>,
}
/// Çizgiler değişmez ve paylaşılır; aynı nesneyse aynı çizgidir. Böylece geri alma kopyaları ucuzdur.
impl PartialEq for Layer {
    fn eq(&self, o: &Layer) -> bool {
        self.id == o.id && self.alpha == o.alpha && self.hide == o.hide && same(&self.strokes, &o.strokes)
    }
}
fn same(a: &[Arc<Stroke>], b: &[Arc<Stroke>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Arc::ptr_eq(x, y))
}
/// Alttan üste katmanlar.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Paint {
    pub layers: Vec<Layer>,
}
impl Paint {
    /// Görünen bir çizgi var mı?
    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(|l| l.hide || l.alpha <= 0.0 || l.strokes.iter().all(|s| s.nib == Nib::Erase))
    }
    /// Gizli katmanlarda bile olsa çizilmiş bir şey var mı?
    pub fn any(&self) -> bool {
        self.layers.iter().any(|l| !l.strokes.is_empty())
    }
    pub fn add(&mut self) -> Option<u32> {
        if self.layers.len() >= MAX_LAYERS {
            return None;
        }
        let id = self.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        self.layers.push(Layer { id, alpha: 1.0, hide: false, strokes: Vec::new() });
        Some(id)
    }
}

/// Orandan hedef piksele doğrusal dönüşüm; çevirme, ufuk düzeltme ve kırpma bunun içindedir.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Map {
    pub o: (f32, f32),
    pub x: (f32, f32),
    pub y: (f32, f32),
}
impl Map {
    pub fn of(f: impl Fn((f32, f32)) -> (f32, f32)) -> Map {
        let (o, x, y) = (f((0.0, 0.0)), f((1.0, 0.0)), f((0.0, 1.0)));
        Map { o, x: (x.0 - o.0, x.1 - o.1), y: (y.0 - o.0, y.1 - o.1) }
    }
    pub fn scale(w: f32, h: f32) -> Map {
        Map { o: (0.0, 0.0), x: (w, 0.0), y: (0.0, h) }
    }
    pub fn at(&self, p: (f32, f32)) -> (f32, f32) {
        (self.o.0 + p.0 * self.x.0 + p.1 * self.y.0, self.o.1 + p.0 * self.x.1 + p.1 * self.y.1)
    }
}

/// Hedef pikselde bir çizgi örneği: konum, yarıçap, yoğunluk.
type Dot = [f32; 4];
/// `pts[i]` çevresindeki eğri parçası; komşu parçalar orta noktalarda birleşir. Böylece çizerken eklenen parça, bitmiş çizgide de aynıdır.
fn piece(s: &Stroke, m: &Map, unit: f32, i: usize, end: bool, out: &mut Vec<Dot>) {
    let n = s.pts.len();
    let dot = |k: usize| -> Dot {
        let (x, y, p) = s.pts[k];
        let q = m.at((x, y));
        [q.0, q.1, (s.size * 0.5 * unit * s.nib.width(p)).max(0.35), s.nib.flow(p)]
    };
    let mid = |a: Dot, b: Dot| -> Dot { std::array::from_fn(|k| (a[k] + b[k]) * 0.5) };
    let c = dot(i);
    if s.sharp {
        return out.push(c);
    }
    let from = if i == 0 { c } else { mid(dot(i - 1), c) };
    let to = if i + 1 < n { mid(c, dot(i + 1)) } else { c };
    if i + 1 == n && !end {
        return;
    }
    if out.is_empty() {
        out.push(from);
    }
    let len = ((c[0] - from[0]).hypot(c[1] - from[1])) + (to[0] - c[0]).hypot(to[1] - c[1]);
    let k = ((len / (c[2] * 0.4).max(1.5)).ceil() as usize).clamp(1, 32);
    for j in 1..=k {
        let t = j as f32 / k as f32;
        let (a, b, d) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        out.push(std::array::from_fn(|q| a * from[q] + b * c[q] + d * to[q]));
    }
}
fn dots(s: &Stroke, m: &Map, unit: f32) -> Vec<Dot> {
    let mut v = Vec::with_capacity(s.pts.len() * 3);
    for i in 0..s.pts.len() {
        piece(s, m, unit, i, true, &mut v);
    }
    v
}
/// Gözle ayırt edilemeyen ara örnekleri atar (sapma pikselin onda birinden küçük). Kalın fırçada iş buna göre azalır.
fn thin(d: &[Dot], nib: Nib) -> Vec<Dot> {
    let slack = |r: f32| match nib {
        Nib::Air => (r * 0.01).max(0.1),
        Nib::Neon => (r * 0.004).max(0.1),
        _ => 0.1,
    };
    if d.len() < 3 {
        return d.to_vec();
    }
    let mut keep = vec![false; d.len()];
    (keep[0], keep[d.len() - 1]) = (true, true);
    let mut todo = vec![(0, d.len() - 1)];
    while let Some((i, j)) = todo.pop() {
        let (a, b) = (d[i], d[j]);
        let v = (b[0] - a[0], b[1] - a[1]);
        let vv = v.0 * v.0 + v.1 * v.1;
        let (mut worst, mut at) = (0.0, i);
        for k in i + 1..j {
            let q = d[k];
            let t = if vv > 1e-6 { (((q[0] - a[0]) * v.0 + (q[1] - a[1]) * v.1) / vv).clamp(0.0, 1.0) } else { 0.0 };
            let e = len(q[0] - a[0] - v.0 * t, q[1] - a[1] - v.1 * t).max((q[2] - a[2] - (b[2] - a[2]) * t).abs()).max((q[3] - a[3] - (b[3] - a[3]) * t).abs() * 12.0);
            if e > worst {
                (worst, at) = (e, k);
            }
        }
        if worst > slack(a[2].min(b[2])) {
            keep[at] = true;
            todo.extend([(i, at), (at, j)]);
        }
    }
    d.iter().zip(keep).filter(|q| q.1).map(|q| *q.0).collect()
}
fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
/// Örneklerin boyayabileceği alan: x0, y0, x1, y1 (son dahil değil).
fn area(d: &[Dot], nib: Nib) -> [i32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in d {
        let r = p[2] * nib.reach() + 1.5;
        b = [b[0].min(p[0] - r), b[1].min(p[1] - r), b[2].max(p[0] + r), b[3].max(p[1] + r)];
    }
    if d.is_empty() { [0; 4] } else { [b[0].floor() as i32, b[1].floor() as i32, b[2].ceil() as i32, b[3].ceil() as i32] }
}
fn meets(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Kaligrafi ucu: 45 derece eğik, eninin dörtte biri kalınlıkta.
const NIB_THIN: f32 = 0.25;

/// Çizginin örneklerini kaplama maskesine işler. Üst üste binen parçalar toplanmaz, büyüğü kalır; yarı saydam çizgi kendi üstünden geçince koyulaşmaz.
/// Sonuç: dokunulan alan (hedefteki yeri).
fn cover(mask: &mut [u8], at: [i32; 4], d: &[Dot], nib: Nib, m: &Map) -> [i32; 4] {
    let mut hit = [at[2], at[3], at[0], at[1]];
    let w = (at[2] - at[0]) as usize;
    // Uç, fotoğrafla birlikte döner.
    let l = m.x.0.hypot(m.x.1).max(1e-6);
    let (ux, uy) = (m.x.0 / l, m.x.1 / l);
    let flip = if m.x.0 * m.y.1 - m.x.1 * m.y.0 < 0.0 { -1.0 } else { 1.0 };
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let (nx, ny) = ((ux + uy * flip) * k, (uy - ux * flip) * k);
    // Uçtaki elipsi daireye çeviren uzay.
    let bend = |x: f32, y: f32| if nib == Nib::Brush { (x * nx + y * ny, (y * nx - x * ny) / NIB_THIN) } else { (x, y) };
    let one = [d[0], d[0]];
    let pairs: Box<dyn Iterator<Item = &[Dot]>> = if d.len() == 1 { Box::new(std::iter::once(&one[..])) } else { Box::new(d.windows(2)) };
    for q in pairs {
        let (a, b) = (q[0], q[1]);
        let r = a[2].max(b[2]) * nib.reach() + 1.0;
        let x0 = ((a[0].min(b[0]) - r).floor() as i32).max(at[0]);
        let x1 = ((a[0].max(b[0]) + r).ceil() as i32).min(at[2]);
        let y0 = ((a[1].min(b[1]) - r).floor() as i32).max(at[1]);
        let y1 = ((a[1].max(b[1]) + r).ceil() as i32).min(at[3]);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        hit = [hit[0].min(x0), hit[1].min(y0), hit[2].max(x1), hit[3].max(y1)];
        let v = bend(b[0] - a[0], b[1] - a[1]);
        let vv = v.0 * v.0 + v.1 * v.1;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        for y in y0..y1 {
            // Parçanın bu satıra ulaşabilen bölümü; eğik uzun parçalarda boş pikseller hiç gezilmez.
            let fy = y as f32 + 0.5 - a[1];
            let (t0, t1) = if dy.abs() > 1e-3 { let (p, q) = ((fy - r) / dy, (fy + r) / dy); (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0)) } else { (0.0, 1.0) };
            let (p, q) = (a[0] + dx * t0, a[0] + dx * t1);
            let (x0, x1) = (((p.min(q) - r).floor() as i32).max(x0), ((p.max(q) + r).ceil() as i32).min(x1));
            if x0 >= x1 {
                continue;
            }
            let row = (y - at[1]) as usize * w;
            let line = &mut mask[row + (x0 - at[0]) as usize..row + (x1 - at[0]) as usize];
            // Satırda bir piksel sağa gidince eğik uzaydaki adım.
            let (c0, cx) = (bend(x0 as f32 + 0.5 - a[0], fy), bend(1.0, 0.0));
            let g = Row { c: c0, d: cx, v, k: if vv > 1e-6 { 1.0 / vv } else { 0.0 }, r: a[2], dr: b[2] - a[2], f: a[3] * 255.0, df: (b[3] - a[3]) * 255.0 };
            match nib {
                Nib::Air => g.run(line, |dist, rad| soft(1.0 - dist / rad)),
                Nib::Neon => g.run(line, |dist, rad| {
                    let halo = (1.0 - (dist - rad) / (rad * 2.2)).max(0.0);
                    let core = 0.5 + 0.5 * soft((rad - dist) / (rad * 0.7).max(1.0));
                    if dist < rad { core } else { 0.45 * halo * halo }
                }),
                // Eğik uzayda bir birim, dar yönde dörtte bir pikseldir.
                Nib::Brush => g.run(line, |dist, rad| ((rad - dist) * 0.5 + 0.5).clamp(0.0, 1.0)),
                _ => g.run(line, |dist, rad| (rad - dist + 0.5).clamp(0.0, 1.0)),
            }
        }
    }
    hit
}
/// Bir satırın sabitleri. Döngüde dallanma yoktur; derleyici dört pikseli birden işler.
struct Row {
    c: (f32, f32),
    d: (f32, f32),
    v: (f32, f32),
    k: f32,
    r: f32,
    dr: f32,
    f: f32,
    df: f32,
}
impl Row {
    #[inline(always)]
    fn run(&self, line: &mut [u8], edge: impl Fn(f32, f32) -> f32) {
        let mut buf = [0f32; 64];
        for (n, part) in line.chunks_mut(64).enumerate() {
            let x0 = (n * 64) as f32;
            for (i, o) in buf.iter_mut().enumerate() {
                let x = x0 + i as i32 as f32;
                let c = (self.c.0 + self.d.0 * x, self.c.1 + self.d.1 * x);
                let t = ((c.0 * self.v.0 + c.1 * self.v.1) * self.k).max(0.0).min(1.0);
                let dist = len(c.0 - self.v.0 * t, c.1 - self.v.1 * t);
                *o = edge(dist, self.r + self.dr * t) * (self.f + self.df * t) + 0.5;
            }
            for (o, e) in part.iter_mut().zip(&buf) {
                *o = (*o).max(*e as i32 as u8);
            }
        }
    }
}
/// Kâğıt dokusu: komşu düğümler arasında yumuşatılmış, her çalıştırmada aynı gürültü.
fn grain(x: f32, y: f32) -> f32 {
    let h = |i: i32, j: i32| {
        let mut n = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77);
        n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
        ((n ^ (n >> 13)) & 0xffff) as f32 / 65535.0
    };
    // `floor` yerine tam sayıya çevirme: bu kod her pikselde çalışır.
    let down = |a: f32| { let i = a as i32; i - (a < i as f32) as i32 };
    let (i, j) = (down(x), down(y));
    let (u, v) = (x - i as f32, y - j as f32);
    let top = h(i, j) * (1.0 - u) + h(i + 1, j) * u;
    let low = h(i, j + 1) * (1.0 - u) + h(i + 1, j + 1) * u;
    top * (1.0 - v) + low * v
}
/// Maskeyi katman karesine boyar (BGRA, önceden çarpılmış).
fn lay(px: &mut [u8], mask: &[u8], at: [i32; 4], hit: [i32; 4], s: &Stroke, m: &Map, unit: f32) {
    let w = (at[2] - at[0]) as usize;
    let c = [(s.rgb & 255) as f32, (s.rgb >> 8 & 255) as f32, (s.rgb >> 16 & 255) as f32];
    let det = m.x.0 * m.y.1 - m.x.1 * m.y.0;
    // Doku fotoğrafa yapışıktır: bir düğüm uzun kenarın binde 0,7'si.
    let (lx, ly) = (m.x.0.hypot(m.x.1) / (unit * 0.7), m.y.0.hypot(m.y.1) / (unit * 0.7));
    for (i, k) in (hit[1]..hit[3]).flat_map(|y| { let o = (y - at[1]) as usize * w; o + (hit[0] - at[0]) as usize..o + (hit[2] - at[0]).max(hit[0] - at[0]) as usize }).map(|i| (i, mask[i])).filter(|q| q.1 > 0) {
        let v = k as f32 / 255.0;
        let (mut a, mut col) = (v * s.alpha, c);
        match s.nib {
            Nib::Pencil => {
                let (x, y) = ((at[0] as usize + i % w) as f32 + 0.5 - m.o.0, (at[1] as usize + i / w) as f32 + 0.5 - m.o.1);
                let (u, t) = ((x * m.y.1 - y * m.y.0) / det, (y * m.x.0 - x * m.x.1) / det);
                a *= soft((grain(u * lx, t * ly) - 0.12) * 1.9 + v * 0.25);
            }
            Nib::Neon if v >= 0.5 => {
                let t = (v - 0.5) * 2.0;
                a = s.alpha * (0.45 + 0.55 * (t * 4.0).min(1.0));
                col = c.map(|q| q + (255.0 - q) * t * 0.85);
            }
            _ => {}
        }
        let d = &mut px[i * 4..i * 4 + 4];
        let q = 1.0 - a;
        if s.nib == Nib::Erase {
            d.iter_mut().for_each(|o| *o = (*o as f32 * q + 0.5) as u8);
        } else {
            for o in 0..3 {
                d[o] = (col[o] * a + d[o] as f32 * q + 0.5) as u8;
            }
            d[3] = (255.0 * a + d[3] as f32 * q + 0.5) as u8;
        }
    }
}
/// `src` karesini `dst` üstüne koyar; ikisi de önceden çarpılmıştır.
fn over(dst: &mut [u8], src: &[u8], alpha: f32) {
    let k = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        if s[3] == 0 {
            continue;
        }
        let q = 255 - (s[3] as u32 * k >> 8);
        for o in 0..4 {
            d[o] = ((s[o] as u32 * k >> 8) + (d[o] as u32 * q + 127) / 255).min(255) as u8;
        }
    }
}
/// Hazırlanmış çizgi: örnekleri ve boyadığı alan.
struct Ready<'a>(&'a Stroke, Vec<Dot>, [i32; 4]);
fn ready<'a>(s: &'a Stroke, m: &Map, unit: f32) -> Ready<'a> {
    let d = thin(&dots(s, m, unit), s.nib);
    let b = area(&d, s.nib);
    Ready(s, d, b)
}
fn put(px: &mut [u8], mask: &mut [u8], at: [i32; 4], q: &Ready, m: &Map, unit: f32) {
    if q.1.is_empty() || !meets(at, q.2) {
        return;
    }
    let hit = cover(mask, at, &q.1, q.0.nib, m);
    lay(px, mask, at, hit, q.0, m, unit);
    // Maske sıradaki çizgi için temizlenir.
    let w = (at[2] - at[0]) as usize;
    for y in hit[1]..hit[3] {
        let o = (y - at[1]) as usize * w;
        mask[o + (hit[0] - at[0]) as usize..o + (hit[2] - at[0]) as usize].fill(0);
    }
}
fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16)
}
/// İşleri çekirdeklere bölüştürür; sonuç sırası değişmez.
fn spread<T: Sync, U: Send>(v: &[T], f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let n = cores().min(v.len());
    if n < 2 {
        return v.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (f, next) = (&f, &next);
    let mut out: Vec<(usize, U)> = std::thread::scope(|s| {
        let work = move || {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(q) = v.get(i) else { return mine };
                mine.push((i, f(q)));
            }
        };
        let h: Vec<_> = (0..n).map(|_| s.spawn(work)).collect();
        h.into_iter().flat_map(|h| h.join().expect("çizim iş parçacığı")).collect()
    });
    out.sort_by_key(|q| q.0);
    out.into_iter().map(|q| q.1).collect()
}

/// Çizimi bitmiş görüntüye tam çözünürlükte basar. `unit`: fotoğrafın uzun kenarının binde biri, çıktı pikseli olarak.
pub fn burn(p: &mut Pix, paint: &Paint, m: &Map, unit: f32) -> Res<()> {
    if paint.is_empty() {
        return Ok(());
    }
    let ls: Vec<(f32, Vec<Ready>)> = paint.layers.iter().filter(|l| !l.hide && l.alpha > 0.0).map(|l| (l.alpha, l.strokes.iter().map(|s| ready(s, m, unit)).collect())).collect();
    let (w, h) = (p.w as i32, p.h as i32);
    let mut tiles = Vec::new();
    for y in (0..h).step_by(TILE as usize) {
        for x in (0..w).step_by(TILE as usize) {
            let at = [x, y, (x + TILE).min(w), (y + TILE).min(h)];
            if ls.iter().any(|l| l.1.iter().any(|q| q.0.nib != Nib::Erase && meets(at, q.2))) {
                tiles.push(at);
            }
        }
    }
    for part in tiles.chunks(cores() * 4) {
        crate::sinir::check()?;
        let done = spread(part, |at| {
            let n = ((at[2] - at[0]) * (at[3] - at[1])) as usize;
            let (mut sum, mut px, mut mask) = (vec![0u8; n * 4], vec![0u8; n * 4], vec![0u8; n]);
            for (alpha, qs) in &ls {
                px.fill(0);
                qs.iter().for_each(|q| put(&mut px, &mut mask, *at, q, m, unit));
                over(&mut sum, &px, *alpha);
            }
            sum
        });
        for (at, src) in part.iter().zip(done) {
            let tw = (at[2] - at[0]) as usize * 4;
            for (k, y) in (at[1]..at[3]).enumerate() {
                let o = (y as usize * p.w as usize + at[0] as usize) * 4;
                over(&mut p.data[o..o + tw], &src[k * tw..(k + 1) * tw], 1.0);
            }
        }
    }
    Ok(())
}

type At = (i32, i32);
struct Live {
    layer: u32,
    s: Stroke,
    /// İşlenmiş nokta sayısı ve son örnek; yeni noktalar yalnız kendi karelerini yeniler.
    done: usize,
    last: Option<Dot>,
    mask: HashMap<At, Vec<u8>>,
}
/// Katman, çizgi sayısı (eklenmeden önce) ve çizginin değiştirdiği karelerin eski hâli.
struct Step(u32, usize, Vec<(At, Option<Vec<u8>>)>);
const BACK: usize = 96 << 20;
/// Ekrandaki çizim: katmanların boyanmış kareleri. Yalnız değişen kareler yenilenir.
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    m: Map,
    unit: f32,
    have: Vec<Layer>,
    px: HashMap<(u32, At), Vec<u8>>,
    /// Süren çizgi ve aynadaki eşi.
    live: [Option<Live>; 2],
    /// Son çizgilerden önceki kareler; geri alma katmanı baştan çizmez.
    back: Vec<Step>,
    /// Birleştirilmesi ve ekran kartına yeniden yüklenmesi gereken kareler.
    dirty: BTreeSet<At>,
}
impl Canvas {
    /// `nat`: özgün ölçü. Ekran için uzun kenar 4096 pikselle sınırlıdır; dosyaya tam ölçüde yazılır.
    pub fn new(nat: (f32, f32)) -> Canvas {
        let k = (4096.0 / nat.0.max(nat.1).max(1.0)).min(1.0).max(1600.0 / nat.0.max(nat.1).max(1.0)).min(8.0);
        let (w, h) = ((nat.0 * k).round().max(1.0), (nat.1 * k).round().max(1.0));
        Canvas { w: w as i32, h: h as i32, m: Map::scale(w, h), unit: w.max(h) / 1000.0, have: Vec::new(), px: HashMap::new(), live: [None, None], back: Vec::new(), dirty: BTreeSet::new() }
    }
    fn tile(&self, t: At) -> [i32; 4] {
        [t.0 * TILE, t.1 * TILE, ((t.0 + 1) * TILE).min(self.w), ((t.1 + 1) * TILE).min(self.h)]
    }
    fn tiles(&self, b: [i32; 4]) -> Vec<At> {
        let (x0, y0, x1, y1) = (b[0].max(0), b[1].max(0), b[2].min(self.w), b[3].min(self.h));
        if x0 >= x1 || y0 >= y1 {
            return Vec::new();
        }
        (y0 / TILE..=(y1 - 1) / TILE).flat_map(|y| (x0 / TILE..=(x1 - 1) / TILE).map(move |x| (x, y))).collect()
    }
    /// Çizimin yeni haline geçer: eklenen çizgi üste boyanır, geri alınanda yalnız dokunduğu kareler yeniden çizilir.
    pub fn sync(&mut self, p: &Paint) {
        if self.have == p.layers {
            return;
        }
        let old = std::mem::take(&mut self.have);
        for o in old.iter().filter(|o| !p.layers.iter().any(|l| l.id == o.id)) {
            let gone: Vec<At> = self.px.keys().filter(|k| k.0 == o.id).map(|k| k.1).collect();
            self.back.retain(|s| s.0 != o.id);
            for t in gone {
                self.px.remove(&(o.id, t));
                self.dirty.insert(t);
            }
        }
        let order = |v: &[Layer]| v.iter().map(|l| (l.id, l.alpha.to_bits(), l.hide)).collect::<Vec<_>>();
        if order(&old) != order(&p.layers) {
            self.dirty.extend(self.px.keys().map(|k| k.1));
        }
        for l in &p.layers {
            let before = old.iter().find(|o| o.id == l.id).map_or(&[][..], |o| &o.strokes[..]);
            let keep = before.iter().zip(&l.strokes).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
            let (gone, new) = (&before[keep..], &l.strokes[keep..]);
            if gone.is_empty() && new.is_empty() {
                continue;
            }
            // Yalnız son çizgiler geri alındıysa eski kareler yerine konur.
            if new.is_empty() {
                let n = self.back.iter().rev().take_while(|s| s.0 == l.id && s.1 >= keep).count();
                if self.back.len().checked_sub(n).and_then(|i| self.back.get(i)).is_some_and(|s| s.0 == l.id && s.1 == keep) {
                    for Step(id, _, v) in self.back.split_off(self.back.len() - n).into_iter().rev() {
                        for (t, px) in v {
                            match px {
                                Some(px) => self.px.insert((id, t), px),
                                None => self.px.remove(&(id, t)),
                            };
                            self.dirty.insert(t);
                        }
                    }
                    continue;
                }
            }
            let fresh: Vec<Ready> = new.iter().map(|s| ready(s, &self.m, self.unit)).collect();
            let mut hit: BTreeSet<At> = fresh.iter().flat_map(|q| self.tiles(q.2)).collect();
            let redo = !gone.is_empty();
            for s in gone {
                hit.extend(self.tiles(ready(s, &self.m, self.unit).2));
            }
            let all: Vec<Ready> = if redo { l.strokes[..keep].iter().map(|s| ready(s, &self.m, self.unit)).chain(new.iter().map(|s| ready(s, &self.m, self.unit))).collect() } else { fresh };
            let work: Vec<(At, Option<Vec<u8>>)> = hit.iter().map(|t| (*t, if redo { None } else { self.px.get(&(l.id, *t)).cloned() })).collect();
            let this = &*self;
            let done = spread(&work, |(t, base)| {
                let at = this.tile(*t);
                let n = ((at[2] - at[0]) * (at[3] - at[1])) as usize;
                let (mut px, mut mask) = (base.clone().unwrap_or_else(|| vec![0; n * 4]), vec![0; n]);
                all.iter().for_each(|q| put(&mut px, &mut mask, at, q, &this.m, this.unit));
                px.iter().any(|v| *v > 0).then_some(px)
            });
            let mut old = Vec::new();
            for (t, px) in hit.iter().zip(done) {
                let was = match px {
                    Some(px) => self.px.insert((l.id, *t), px),
                    None => self.px.remove(&(l.id, *t)),
                };
                old.push((*t, was));
            }
            if redo {
                self.back.retain(|s| s.0 != l.id);
            } else {
                self.back.push(Step(l.id, keep, old));
                let size = |s: &Step| s.2.iter().map(|q| q.1.as_ref().map_or(0, |p| p.len())).sum::<usize>();
                let mut sum: usize = self.back.iter().map(size).sum();
                while sum > BACK && self.back.len() > 1 {
                    sum -= size(&self.back.remove(0));
                }
            }
            self.dirty.extend(hit);
        }
        self.have = p.layers.clone();
    }
    /// Süren çizginin yeni noktalarını işler. `None` çizgiyi bitirir ya da siler.
    pub fn live(&mut self, slot: usize, s: Option<(u32, &Stroke)>) {
        let Some((layer, s)) = s else {
            if let Some(l) = self.live[slot].take() {
                self.dirty.extend(l.mask.into_keys());
            }
            return;
        };
        // Şekillerde her hareket çizginin tümünü değiştirir.
        let grows = self.live[slot].as_ref().is_some_and(|l| l.layer == layer && !s.sharp && l.s.nib == s.nib && l.s.pts.len() <= s.pts.len() && l.done <= s.pts.len());
        if !grows {
            self.live(slot, None);
            self.live[slot] = Some(Live { layer, s: s.clone(), done: 0, last: None, mask: HashMap::new() });
        }
        let Some(mut l) = self.live[slot].take() else { return };
        l.s = s.clone();
        let mut v: Vec<Dot> = l.last.into_iter().collect();
        if s.sharp {
            v = dots(s, &self.m, self.unit);
        } else {
            // Son nokta, komşusu gelene kadar bekler.
            while l.done + 1 < s.pts.len() {
                piece(s, &self.m, self.unit, l.done, false, &mut v);
                l.done += 1;
            }
            if v.is_empty() {
                let d = dots(s, &self.m, self.unit);
                v.extend(d.first());
            }
            l.last = if l.done > 0 { v.last().copied() } else { None };
        }
        if !v.is_empty() {
            for t in self.tiles(area(&v, s.nib)) {
                let at = self.tile(t);
                let mask = l.mask.entry(t).or_insert_with(|| vec![0; ((at[2] - at[0]) * (at[3] - at[1])) as usize]);
                cover(mask, at, &v, s.nib, &self.m);
                self.dirty.insert(t);
            }
        }
        self.live[slot] = Some(l);
    }
    /// Değişen karelerin birleştirilmiş görüntüsü; tümüyle boş kare `None`.
    pub fn flush(&mut self) -> Vec<(At, [i32; 4], Option<Vec<u8>>)> {
        let v: Vec<At> = std::mem::take(&mut self.dirty).into_iter().collect();
        let this = &*self;
        let out = spread(&v, |t| {
            let at = this.tile(*t);
            let n = ((at[2] - at[0]) * (at[3] - at[1])) as usize * 4;
            let mut sum: Option<Vec<u8>> = None;
            for l in this.have.iter().filter(|l| !l.hide && l.alpha > 0.0) {
                let base = this.px.get(&(l.id, *t));
                let mut own: Option<Vec<u8>> = None;
                for (q, m) in this.live.iter().flatten().filter(|q| q.layer == l.id).filter_map(|q| Some((q, q.mask.get(t)?))) {
                    let px = own.get_or_insert_with(|| base.cloned().unwrap_or_else(|| vec![0; n]));
                    lay(px, m, at, at, &q.s, &this.m, this.unit);
                }
                if let Some(px) = own.as_ref().or(base) {
                    over(sum.get_or_insert_with(|| vec![0; n]), px, l.alpha);
                }
            }
            (*t, at, sum.filter(|s| s.iter().any(|v| *v > 0)))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(nib: Nib, pts: &[(f32, f32)]) -> Arc<Stroke> {
        Arc::new(Stroke { nib, rgb: 0xff0000, size: 40.0, alpha: 1.0, pts: pts.iter().map(|p| (p.0, p.1, REST)).collect(), sharp: false })
    }
    fn paint(v: Vec<Vec<Arc<Stroke>>>) -> Paint {
        Paint { layers: v.into_iter().enumerate().map(|(i, strokes)| Layer { id: i as u32 + 1, alpha: 1.0, hide: false, strokes }).collect() }
    }
    fn white(w: u32, h: u32) -> Pix {
        Pix { w, h, data: vec![255; (w * h * 4) as usize], opaque: true }
    }
    fn burned(p: &Paint, w: u32, h: u32) -> Pix {
        let mut q = white(w, h);
        burn(&mut q, p, &Map::scale(w as f32, h as f32), w.max(h) as f32 / 1000.0).unwrap();
        q
    }
    fn at(p: &Pix, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * p.w + x) * 4) as usize;
        [p.data[i + 2], p.data[i + 1], p.data[i]]
    }
    /// Tuvalin bütün kareleri tek görüntüde.
    fn whole(c: &mut Canvas, keep: &mut Vec<u8>) {
        keep.resize((c.w * c.h * 4) as usize, 0);
        for (_, at, px) in c.flush() {
            let tw = (at[2] - at[0]) as usize * 4;
            for (k, y) in (at[1]..at[3]).enumerate() {
                let o = ((y * c.w + at[0]) * 4) as usize;
                match &px {
                    Some(px) => keep[o..o + tw].copy_from_slice(&px[k * tw..(k + 1) * tw]),
                    None => keep[o..o + tw].fill(0),
                }
            }
        }
    }
    #[test]
    fn strokes_are_burned_in_at_any_size() {
        for (w, h) in [(1000, 600), (300, 180), (2600, 1560)] {
            let p = burned(&paint(vec![vec![stroke(Nib::Pen, &[(0.1, 0.5), (0.5, 0.5), (0.9, 0.5)])]]), w, h);
            assert_eq!(at(&p, w / 2, h / 2), [255, 0, 0], "{w}x{h}");
            assert_eq!(at(&p, w / 2, h / 2 + w * 15 / 1000), [255, 0, 0], "kalınlık {w}x{h}");
            assert_eq!(at(&p, w / 2, h / 2 + w * 25 / 1000), [255, 255, 255], "taşma {w}x{h}");
        }
    }
    #[test]
    fn a_see_through_stroke_does_not_darken_itself() {
        let mut s = (*stroke(Nib::High, &[(0.2, 0.5), (0.8, 0.5), (0.2, 0.5), (0.8, 0.5)])).clone();
        s.alpha = 0.4;
        let p = burned(&paint(vec![vec![Arc::new(s)]]), 800, 800);
        assert_eq!(at(&p, 300, 400), at(&p, 500, 400));
        assert!((150..=156).contains(&at(&p, 400, 400)[1]), "{:?}", at(&p, 400, 400));
    }
    #[test]
    fn the_eraser_only_touches_its_own_layer() {
        let line = [(0.1, 0.5), (0.9, 0.5)];
        let cut = [(0.5, 0.1), (0.5, 0.9)];
        let mut blue = (*stroke(Nib::Pen, &line)).clone();
        blue.rgb = 0x0000ff;
        let p = burned(&paint(vec![vec![Arc::new(blue)], vec![stroke(Nib::Pen, &line), stroke(Nib::Erase, &cut)]]), 600, 600);
        assert_eq!(at(&p, 150, 300), [255, 0, 0]);
        assert_eq!(at(&p, 300, 300), [0, 0, 255], "silinen yerden alttaki katman görünmeli");
        assert_eq!(at(&p, 300, 150), [255, 255, 255], "silgi fotoğrafa dokunmamalı");
    }
    #[test]
    fn hidden_and_faded_layers() {
        let mut q = paint(vec![vec![stroke(Nib::Pen, &[(0.1, 0.5), (0.9, 0.5)])]]);
        q.layers[0].alpha = 0.5;
        assert!((125..=130).contains(&at(&burned(&q, 400, 400), 200, 200)[1]));
        q.layers[0].hide = true;
        assert!(q.is_empty());
        assert_eq!(burned(&q, 400, 400).data, white(400, 400).data);
    }
    /// Çizerken, bitince, geri alınca ve baştan açınca ekranda aynı görüntü durmalı.
    #[test]
    fn the_canvas_matches_a_fresh_render_after_every_step() {
        let curve: Vec<(f32, f32)> = (0..60).map(|i| (0.1 + i as f32 * 0.013, 0.5 + (i as f32 * 0.25).sin() * 0.3)).collect();
        for nib in Nib::ALL {
            let (a, b) = (stroke(Nib::Pen, &[(0.2, 0.2), (0.7, 0.8)]), stroke(nib, &curve));
            let fresh = |p: &Paint| { let (mut c, mut v) = (Canvas::new((1000.0, 700.0)), Vec::new()); c.sync(p); whole(&mut c, &mut v); v.resize((c.w * c.h * 4) as usize, 0); v };
            let (one, two) = (paint(vec![vec![a.clone()], vec![]]), paint(vec![vec![a.clone(), b.clone()], vec![]]));
            let (mut c, mut v) = (Canvas::new((1000.0, 700.0)), Vec::new());
            c.sync(&one);
            whole(&mut c, &mut v);
            assert_eq!(v, fresh(&one));
            // Noktalar öbek öbek gelir.
            for n in [1, 2, 5, 6, 30, 59, 60] {
                let mut part = (*b).clone();
                part.pts.truncate(n);
                c.live(0, Some((1, &part)));
                whole(&mut c, &mut v);
            }
            assert_ne!(v, fresh(&one), "{nib:?} çizilirken görünmüyor");
            c.live(0, None);
            c.sync(&two);
            whole(&mut c, &mut v);
            assert!(v == fresh(&two), "{nib:?} bitince farklı");
            c.sync(&one);
            whole(&mut c, &mut v);
            assert!(v == fresh(&one), "{nib:?} geri alınca iz kaldı");
        }
    }
    /// Çizilirken görünen ile bırakınca kalan arasında sıçrama olmamalı (yalnız son yarım parça eklenir).
    #[test]
    fn letting_go_does_not_change_the_line() {
        let s = stroke(Nib::Pen, &(0..40).map(|i| (0.1 + i as f32 * 0.02, 0.3 + (i as f32 * 0.3).cos() * 0.1)).collect::<Vec<_>>());
        let (mut c, mut v, mut w) = (Canvas::new((1200.0, 800.0)), Vec::new(), Vec::new());
        c.sync(&paint(vec![vec![]]));
        for n in 1..=40 {
            let mut p = (*s).clone();
            p.pts.truncate(n);
            c.live(0, Some((1, &p)));
        }
        whole(&mut c, &mut v);
        w.clone_from(&v);
        c.live(0, None);
        c.sync(&paint(vec![vec![s]]));
        whole(&mut c, &mut w);
        let lost = v.chunks_exact(4).zip(w.chunks_exact(4)).filter(|(a, b)| a[3] as i32 - b[3] as i32 > 40).count();
        let more = v.chunks_exact(4).zip(w.chunks_exact(4)).filter(|(a, b)| b[3] as i32 - a[3] as i32 > 40).count();
        assert!(lost < 20 && more < 2500, "eksilen {lost}, eklenen {more}");
    }
    #[test]
    fn a_turned_photo_carries_the_drawing_with_it() {
        let q = paint(vec![vec![stroke(Nib::Brush, &[(0.2, 0.3), (0.6, 0.3), (0.6, 0.8)]), stroke(Nib::Pencil, &[(0.1, 0.9), (0.9, 0.9)])]]);
        let (w, h) = (640u32, 400u32);
        let flat = burned(&q, w, h);
        let mut side = white(h, w);
        // Saat yönünde çeyrek dönüş.
        burn(&mut side, &q, &Map::of(|p| (h as f32 * (1.0 - p.1), w as f32 * p.0)), 0.64).unwrap();
        let (mut worst, mut n) = (0, 0);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (at(&flat, x, y), at(&side, h - 1 - y, x));
                let d = (a[1] as i32 - b[1] as i32).abs();
                worst = worst.max(d);
                n += (d > 6) as u32;
            }
        }
        assert!(n < 40, "{n} nokta farklı, en çok {worst}");
    }
    #[test]
    fn pressure_makes_the_line_wider() {
        let mut s = (*stroke(Nib::Pen, &[(0.1, 0.5), (0.5, 0.5), (0.9, 0.5)])).clone();
        s.pts[0].2 = 0.05;
        s.pts[2].2 = 1.0;
        let p = burned(&paint(vec![vec![Arc::new(s)]]), 1000, 1000);
        let wide = |x: u32| (0..1000).filter(|y| at(&p, x, *y)[1] < 128).count();
        assert!(wide(130) * 2 < wide(870), "{} {}", wide(130), wide(870));
    }
    #[test]
    #[ignore = "süre ölçümü"]
    fn speed_of_each_brush() {
        let pts: Vec<(f32, f32)> = (0..60).map(|i| (0.05 + i as f32 * 0.015, 0.5 + (i as f32 * 0.2).sin() * 0.1)).collect();
        let m = Map::scale(4096.0, 2731.0);
        for nib in Nib::ALL {
            let s = stroke(nib, &pts);
            let all = dots(&s, &m, 4.096).len();
            let q = ready(&s, &m, 4.096);
            let at = [0, 0, 4096, 2731];
            let (mut mask, mut px) = (vec![0; 4096 * 2731], vec![0; 4096 * 2731 * 4]);
            let t = std::time::Instant::now();
            let hit = cover(&mut mask, at, &q.1, nib, &m);
            let (a, t) = (t.elapsed(), std::time::Instant::now());
            lay(&mut px, &mask, at, hit, &s, &m, 4.096);
            println!("{nib:?}: {all} örnek → {}, maske {a:?}, boya {:?}, dolu {}", q.1.len(), t.elapsed(), mask.iter().filter(|v| **v > 0).count());
        }
    }
    #[test]
    #[ignore = "süre ölçümü"]
    fn speed() {
        for size in [6.0, 40.0] {
        let big: Vec<Arc<Stroke>> = (0..300).map(|k| { let mut s = (*stroke(Nib::ALL[k % 6], &(0..60).map(|i| (0.05 + i as f32 * 0.015, 0.1 + (k as f32 * 0.37).fract() * 0.8 + (i as f32 * 0.2).sin() * 0.1)).collect::<Vec<_>>())).clone(); s.size = size; Arc::new(s) }).collect();
        let (mut c, t) = (Canvas::new((6000.0, 4000.0)), std::time::Instant::now());
        c.sync(&paint(vec![big.clone()]));
        c.flush();
        println!("kalınlık {size}: 300 çizgi baştan: {:?}", t.elapsed());
        let mut more = big.clone();
        more.push(big[7].clone());
        c.sync(&paint(vec![more]));
        c.flush();
        let t = std::time::Instant::now();
        c.sync(&paint(vec![big.clone()]));
        c.flush();
        println!("son çizgiyi geri alma: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        c.sync(&paint(vec![big[..299].to_vec()]));
        c.flush();
        println!("eski çizgiyi geri alma: {:?}", t.elapsed());
        let mut s = (*big[1]).clone();
        let pts = std::mem::take(&mut s.pts);
        let mut worst = std::time::Duration::ZERO;
        for p in pts {
            s.pts.push(p);
            let t = std::time::Instant::now();
            c.live(0, Some((1, &s)));
            c.flush();
            worst = worst.max(t.elapsed());
        }
        println!("çizerken en yavaş adım: {worst:?}");
        let (mut p, t) = (white(6000, 4000), std::time::Instant::now());
        burn(&mut p, &paint(vec![big]), &Map::scale(6000.0, 4000.0), 6.0).unwrap();
        println!("24 MP dosyaya: {:?}", t.elapsed());
        }
    }
}
