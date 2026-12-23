//! Aynı ve benzer fotoğraflar: her fotoğrafın küçük bir özeti çıkarılır, özetler karşılaştırılır.
//! Better yalnızca öneride bulunur; hiçbir dosyayı kendiliğinden seçmez ya da silmez.
use crate::album::in_cloud;
use crate::app::*;
use crate::decode::{decode, shrink, Pix, Req};
use crate::dil::tr;
use crate::formats::Kind;
use crate::items::Item;
use crate::loader::Msg;
use crate::trf;
use crate::util::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;

const N: usize = 12;
/// Bir fotoğrafın karşılaştırma özeti.
#[derive(Clone, Debug, PartialEq)]
struct Sig {
    size: u64,
    time: u64,
    dim: (u32, u32),
    /// Komşu alanların aydınlık farkları (9×8).
    hash: u64,
    /// 12×12 aydınlık, ardından 4×4 iki renk farkı.
    tiny: Vec<u8>,
    /// Aynı küçük boya indirilmiş netlik: uzun kenar 640 ve 256.
    sharp: [f32; 2],
    /// Tamamen siyah ya da beyaza kaçmış alan oranı.
    clip: f32,
}
fn luma(c: &[u8]) -> f32 {
    c[0] as f32 * 0.114 + c[1] as f32 * 0.587 + c[2] as f32 * 0.299
}
/// Laplace farkının ortalaması, görüntünün kendi karşıtlığına bölünür: karanlık bir çekim bulanık sayılmaz.
fn sharpness(p: &Pix) -> f32 {
    let (w, h) = (p.w as usize, p.h as usize);
    if w < 8 || h < 8 {
        return 0.0;
    }
    let y: Vec<f32> = p.data.chunks_exact(4).map(luma).collect();
    let mean = y.iter().sum::<f32>() / y.len() as f32;
    let dev = (y.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / y.len() as f32).sqrt();
    let mut v: Vec<f32> = Vec::with_capacity(w * h);
    for j in 1..h - 1 {
        for i in 1..w - 1 {
            let k = j * w + i;
            v.push((4.0 * y[k] - y[k - 1] - y[k + 1] - y[k - w] - y[k + w]).abs());
        }
    }
    // Konu karenin küçük bir bölümü olabilir: en keskin onda bir ölçülür.
    let n = (v.len() / 10).max(1);
    let at = v.len() - n;
    v.select_nth_unstable_by(at, f32::total_cmp);
    v[at..].iter().sum::<f32>() / n as f32 / (dev + 4.0)
}
fn to(p: &Pix, side: u32) -> Pix {
    let m = p.w.max(p.h).max(1);
    let k = side.min(m) as f32 / m as f32;
    shrink(p, ((p.w as f32 * k).round() as u32).max(1), ((p.h as f32 * k).round() as u32).max(1))
}
fn sign(p: &Pix, dim: (u32, u32), size: u64, time: u64) -> Sig {
    let a = to(p, 640);
    let b = to(&a, 256);
    let g = shrink(&a, 9, 8);
    let mut hash = 0u64;
    if (g.w, g.h) == (9, 8) {
        for j in 0..8 {
            for i in 0..8 {
                let q = |x: usize| luma(&g.data[(j * 9 + x) * 4..]);
                hash |= ((q(i + 1) - q(i) > 2.0) as u64) << (j * 8 + i);
            }
        }
    }
    let mut tiny = vec![];
    let cell = |n: usize| {
        let s = shrink(&a, n as u32, n as u32);
        (0..n * n).map(|k| if (s.w, s.h) == (n as u32, n as u32) { [s.data[k * 4], s.data[k * 4 + 1], s.data[k * 4 + 2]] } else { [s.data[0], s.data[1], s.data[2]] }).collect::<Vec<_>>()
    };
    tiny.extend(cell(N).iter().map(|c| luma(c) as u8));
    for c in cell(4) {
        let y = luma(&c);
        tiny.push((128.0 + (c[2] as f32 - y) / 2.0) as u8);
        tiny.push((128.0 + (c[0] as f32 - y) / 2.0) as u8);
    }
    let n = a.data.len() / 4;
    let clip = a.data.chunks_exact(4).map(luma).filter(|y| !(4.0..=251.0).contains(y)).count() as f32 / n as f32;
    Sig { size, time, dim, hash, tiny, sharp: [sharpness(&a), sharpness(&b)], clip }
}
/// Aynı kare mi, ya da aynı anın başka çekimi mi? Pozlama farkı benzerliği bozmaz.
fn alike(a: &Sig, b: &Sig) -> bool {
    let ar = |s: &Sig| (s.dim.0.max(1) as f32 / s.dim.1.max(1) as f32).ln();
    if (a.hash ^ b.hash).count_ones() > 14 || (ar(a) - ar(b)).abs() > 0.05 {
        return false;
    }
    let n = N * N;
    let mean = |s: &Sig| s.tiny[..n].iter().map(|v| *v as f32).sum::<f32>() / n as f32;
    let (ma, mb) = (mean(a), mean(b));
    let dev = |s: &Sig, m: f32| (s.tiny[..n].iter().map(|v| (*v as f32 - m).powi(2)).sum::<f32>() / n as f32).sqrt();
    let (da, db) = (dev(a, ma), dev(b, mb));
    // Neredeyse düz görüntüler (gökyüzü, boş sayfa) birbirine çok benzer; yalnız tıpatıp olanlar eşleşir.
    let (low, hi) = (da.min(db), da.max(db));
    let tint = a.tiny[n..].iter().zip(&b.tiny[n..]).map(|(x, y)| x.abs_diff(*y) as f32).sum::<f32>() / 32.0;
    if low < 6.0 {
        return hi < 7.0 && (ma - mb).abs() < 1.5 && tint < 1.0 && a.tiny[..n].iter().zip(&b.tiny[..n]).all(|(x, y)| x.abs_diff(*y) <= 3);
    }
    let k = (low / hi).max(0.6);
    let diff = a.tiny[..n].iter().zip(&b.tiny[..n]).map(|(x, y)| ((*x as f32 - ma) * if da > db { k } else { 1.0 } - (*y as f32 - mb) * if db > da { k } else { 1.0 }).abs()).sum::<f32>() / n as f32;
    diff < (low * 0.24).min(10.0) && tint < 7.0 && (ma - mb).abs() < 60.0
}

pub const SHARP: u8 = 1;
pub const BIG: u8 = 2;
pub const LIGHT: u8 = 4;
pub const STARS: u8 = 8;
pub const KEPT: u8 = 16;
pub const NAME: u8 = 32;
/// Üstünlük öbeğin hepsine değil, yalnız kimisine karşı.
pub const SOME: u8 = 64;
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub v: Vec<PathBuf>,
    /// İçerikleri bayt bayt aynı.
    pub same: bool,
    pub best: Option<PathBuf>,
    /// Önerinin nedenleri.
    pub why: u8,
}
#[derive(Default)]
pub struct Alike {
    pub groups: Vec<Group>,
    of: HashMap<PathBuf, usize>,
}
impl Alike {
    fn new(groups: Vec<Group>) -> Alike {
        let of = groups.iter().enumerate().flat_map(|(i, g)| g.v.iter().map(move |p| (p.clone(), i))).collect();
        Alike { groups, of }
    }
    pub fn at(&self, p: &Path) -> Option<usize> {
        self.of.get(p).copied()
    }
    pub fn best(&self, p: &Path) -> bool {
        self.at(p).is_some_and(|g| self.groups[g].best.as_deref() == Some(p))
    }
    pub fn moved(&mut self, v: &[(PathBuf, PathBuf)]) {
        for (a, b) in v {
            if let Some(g) = self.of.remove(a) {
                self.of.insert(b.clone(), g);
                let g = &mut self.groups[g];
                g.v.iter_mut().chain(&mut g.best).filter(|p| *p == a).for_each(|p| *p = b.clone());
            }
        }
    }
}

struct One {
    path: PathBuf,
    sig: Sig,
    stars: u8,
    /// Albümde ya da etiketli.
    kept: bool,
}
fn med(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}
/// Hangisi daha iyi ve neden? Belirgin bir fark yoksa öneri yapılmaz.
fn judge(v: &[&One], same: bool) -> (Option<usize>, u8) {
    if same {
        // İçerik aynıyken tek fark dosyanın kendisi: puanı, albümü olan; sonra adı kopya gibi durmayan, sonra eski olan.
        let copy = |o: &One| {
            let s = crate::album::fold(&o.path.file_stem().unwrap_or_default().to_string_lossy());
            s.ends_with(')') || ["kopya", "copy", "yedek"].iter().any(|k| s.contains(k))
        };
        let key = |o: &One| (std::cmp::Reverse(o.stars), !o.kept, copy(o), o.sig.time, o.path.as_os_str().len());
        let i = (0..v.len()).min_by_key(|i| key(v[*i])).unwrap();
        let rest = || v.iter().enumerate().filter(move |(k, _)| *k != i).map(|x| x.1);
        let why = if rest().all(|o| o.stars < v[i].stars) { STARS } else if v[i].kept && rest().all(|o| !o.kept) { KEPT } else { NAME };
        return (Some(i), why);
    }
    let big = v.iter().all(|o| o.sig.dim.0.max(o.sig.dim.1) >= 640);
    let sh = |o: &One| o.sig.sharp[!big as usize];
    let px = |o: &One| o.sig.dim.0 as f32 * o.sig.dim.1 as f32;
    let top = |f: &dyn Fn(&One) -> f32| v.iter().map(|o| f(o)).fold(1e-6, f32::max);
    let (ts, tp) = (top(&sh), top(&px));
    let score = |o: &One| 0.5 * sh(o) / ts + 0.35 * (px(o) / tp).sqrt() - 0.6 * o.sig.clip + 0.12 * o.stars as f32 + 0.04 * o.kept as u8 as f32;
    let i = (0..v.len()).max_by(|a, b| score(v[*a]).total_cmp(&score(v[*b]))).unwrap();
    let rest: Vec<&&One> = v.iter().enumerate().filter(|(k, _)| *k != i).map(|x| x.1).collect();
    let mut why = 0;
    if sh(v[i]) > 1.12 * med(rest.iter().map(|o| sh(o)).collect()) {
        why |= SHARP;
    }
    if px(v[i]) > 1.15 * med(rest.iter().map(|o| px(o)).collect()) {
        why |= BIG;
    }
    if v[i].sig.clip + 0.03 < med(rest.iter().map(|o| o.sig.clip).collect()) {
        why |= LIGHT;
    }
    if rest.iter().all(|o| o.stars < v[i].stars) {
        why |= STARS;
    }
    if v[i].kept && rest.iter().all(|o| !o.kept) {
        why |= KEPT;
    }
    if why == 0 {
        // Çoğu iyi, biri kötüyse ortalamaya bakmak kötü olanı gizler.
        let low = |f: &dyn Fn(&One) -> f32| rest.iter().map(|o| f(o)).fold(f32::MAX, f32::min);
        why |= if sh(v[i]) > 1.3 * low(&sh) { SHARP } else { 0 } | if px(v[i]) > 1.3 * low(&px) { BIG } else { 0 };
        why |= if why > 0 { SOME } else { 0 };
    }
    if why == 0 { (None, 0) } else { (Some(i), why) }
}
/// Dosyalar bayt bayt aynı mı?
fn identical(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    let fill = |f: &mut std::fs::File, b: &mut [u8]| {
        let mut n = 0;
        while n < b.len() {
            match f.read(&mut b[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
        Some(n)
    };
    loop {
        match (fill(&mut a, &mut x), fill(&mut b, &mut y)) {
            (Some(n), Some(m)) if n == m && x[..n] == y[..m] => {
                if n < x.len() {
                    return true;
                }
            }
            _ => return false,
        }
    }
}
/// Her öbek ilk fotoğrafına benzeyenlerden oluşur; "a b'ye, b c'ye benziyor" zinciriyle ilgisiz kareler birleşmez.
fn group(v: &[One], stop: &dyn Fn() -> bool) -> Vec<Group> {
    let mut lead: Vec<Vec<usize>> = vec![];
    for (i, o) in v.iter().enumerate() {
        if i % 256 == 0 && stop() {
            return vec![];
        }
        match lead.iter_mut().find(|g| alike(&v[g[0]].sig, &o.sig)) {
            Some(g) => g.push(i),
            None => lead.push(vec![i]),
        }
    }
    let mut out = vec![];
    for g in lead.into_iter().filter(|g| g.len() > 1) {
        if stop() {
            return vec![];
        }
        // Bütün öbek birebir aynıysa öneri görüntüye değil dosyanın adına ve tarihine bakar.
        let mut classes: Vec<Vec<usize>> = vec![];
        for i in g {
            match classes.iter_mut().find(|c| v[c[0]].sig.size == v[i].sig.size && v[c[0]].sig.dim == v[i].sig.dim && identical(&v[c[0]].path, &v[i].path)) {
                Some(c) => c.push(i),
                None => classes.push(vec![i]),
            }
        }
        let mut push = |ix: &[usize], same: bool| {
            let o: Vec<&One> = ix.iter().map(|i| &v[*i]).collect();
            let (b, why) = judge(&o, same);
            out.push(Group { best: b.map(|b| o[b].path.clone()), v: o.iter().map(|o| o.path.clone()).collect(), same, why });
        };
        if classes.len() == 1 {
            push(&classes[0], true);
        } else {
            push(&classes.concat(), false);
        }
    }
    out.sort_by_key(|g| !g.same);
    out
}

type Sigs = HashMap<PathBuf, Sig>;
fn read_cache(f: &Path) -> Sigs {
    let hex = |s: &str| (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect::<Option<Vec<u8>>>()).flatten();
    let one = |l: &str| -> Option<(PathBuf, Sig)> {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 10 {
            return None;
        }
        let tiny = hex(c[6]).filter(|t| t.len() == N * N + 32)?;
        Some((c[0].into(), Sig { size: c[1].parse().ok()?, time: c[2].parse().ok()?, dim: (c[3].parse().ok()?, c[4].parse().ok()?), hash: u64::from_str_radix(c[5], 16).ok()?, tiny, sharp: [c[7].parse().ok()?, c[8].parse().ok()?], clip: c[9].parse().ok()? }))
    };
    std::fs::read_to_string(f).unwrap_or_default().lines().filter_map(one).collect()
}
fn write_cache(f: &Path, m: &Sigs) {
    use std::fmt::Write;
    let mut s = String::new();
    for (p, g) in m.iter().take(60_000) {
        let _ = write!(s, "{}\t{}\t{}\t{}\t{}\t{:x}\t", p.display(), g.size, g.time, g.dim.0, g.dim.1, g.hash);
        for b in &g.tiny {
            let _ = write!(s, "{b:02x}");
        }
        let _ = writeln!(s, "\t{}\t{}\t{}", g.sharp[0], g.sharp[1], g.clip);
    }
    let _ = write_atomic(f, s.as_bytes());
}
/// (yol, boy, tarih, tür, yıldız, albümde)
type Want = (PathBuf, u64, u64, Kind, u8, bool);
pub struct Found {
    pub groups: Vec<Group>,
    /// Açılamayan ve yalnızca bulutta duran dosyalar.
    pub bad: usize,
    pub cloud: usize,
}
fn find(want: Vec<Want>, cache: &Path, stop: &dyn Fn() -> bool, tell: &dyn Fn(f32)) -> Option<Found> {
    let old = read_cache(cache);
    let got: Mutex<Vec<Option<Sig>>> = Mutex::new(want.iter().map(|w| old.get(&w.0).filter(|s| s.size == w.1 && s.time == w.2).cloned()).collect());
    let todo: Vec<usize> = got.lock().unwrap().iter().enumerate().filter(|x| x.1.is_none()).map(|x| x.0).collect();
    let (halt, next, done, cloud) = (AtomicBool::new(false), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    // Büyük ve küçültülmeden açılan dosyalar tek tek: bellek dolmaz.
    let heavy = Mutex::new(());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                crate::album::low();
                while !halt.load(SeqCst) {
                    let Some(&i) = todo.get(next.fetch_add(1, SeqCst)) else { break };
                    let w = &want[i];
                    if in_cloud(&w.0) {
                        cloud.fetch_add(1, SeqCst);
                    } else {
                        let _one = (w.1 > 24 << 20 || w.3 != Kind::Jpeg && w.1 > 6 << 20).then(|| heavy.lock().unwrap_or_else(|e| e.into_inner()));
                        let r = std::panic::catch_unwind(|| decode(&Req { max: Some((640, 640)), ..Req::full(&w.0) }).ok().map(|o| sign(&o.pix, o.info.nat, w.1, w.2)));
                        got.lock().unwrap()[i] = r.ok().flatten();
                    }
                    done.fetch_add(1, SeqCst);
                }
            });
        }
        while !todo.is_empty() && done.load(SeqCst) < todo.len() && !halt.load(SeqCst) {
            halt.store(stop(), SeqCst);
            tell(done.load(SeqCst) as f32 / todo.len() as f32);
            std::thread::sleep(std::time::Duration::from_millis(if todo.len() < 200 { 20 } else { 120 }));
        }
    });
    let got = got.into_inner().unwrap();
    let cloud = cloud.into_inner();
    let fresh: Vec<_> = todo.iter().filter_map(|i| Some((want[*i].0.clone(), got[*i].clone()?))).collect();
    if !fresh.is_empty() {
        // Durdurulsa bile hazır özetler saklanır, sonraki arama kaldığı yerden sürer.
        let mut m: Sigs = want.iter().zip(&got).filter_map(|(w, g)| Some((w.0.clone(), g.clone()?))).collect();
        for (p, s) in old {
            if m.len() < 60_000 {
                m.entry(p).or_insert(s);
            }
        }
        write_cache(cache, &m);
    }
    if halt.load(SeqCst) || stop() {
        return None;
    }
    let bad = got.iter().filter(|g| g.is_none()).count() - cloud;
    let v: Vec<One> = want.into_iter().zip(got).filter_map(|(w, g)| Some(One { path: w.0, sig: g?, stars: w.4, kept: w.5 })).collect();
    let groups = group(&v, stop);
    (!stop()).then_some(Found { groups, bad, cloud })
}

impl App {
    /// Açık listedeki, ana sayfadaysa bütün kitaplıktaki fotoğraflarda aynı ve benzerleri arar.
    pub fn find_alike(&mut self) {
        let all = self.screen == Screen::Home;
        let src: &[Item] = if all { &self.home.lib.photos } else { &self.items };
        let v: Vec<Item> = src.iter().filter(|i| !i.url && i.kind.is_image() && !i.kind.paged() && !matches!(i.kind, Kind::Svg | Kind::Ico | Kind::Meta)).cloned().collect();
        let v = self.by_time(v);
        // RAW ile aynı adlı JPEG aynı çekimdir, benzer diye gösterilmez.
        let stem = |p: &Path| p.with_extension("").to_string_lossy().to_lowercase();
        let own: HashSet<String> = v.iter().filter(|i| i.kind != Kind::Raw).map(|i| stem(&i.path)).collect();
        let kept: HashSet<&PathBuf> = self.book.shelf.m.values().flatten().collect();
        let want: Vec<Want> = v
            .iter()
            .filter(|i| i.kind != Kind::Raw || !own.contains(&stem(&i.path)))
            .map(|i| (i.path.clone(), i.size, i.time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()), i.kind, self.rates.get(&i.path), kept.contains(&i.path)))
            .collect();
        if want.len() < 2 {
            return self.say(if all && self.home.scanning { tr("Kitaplık hazırlanıyor, birazdan yeniden deneyin", "The library is being prepared, try again shortly") } else { tr("Karşılaştıracak en az iki fotoğraf gerekli", "At least two photos are needed to compare") });
        }
        let title = tr("Benzer fotoğraflar aranıyor", "Looking for similar photos");
        if self.jobs.iter().any(|j| j.title == title) {
            return self.say(tr("Arama zaten sürüyor", "A search is already running"));
        }
        let cache = self.st.path.with_file_name("benzer.tsv");
        self.job(title, move |tx, id| {
            let n = want.len();
            let f = find(want, &cache, &crate::guvenli::stopped, &|p| tx.send(Msg::Progress(id, p))).ok_or(crate::guvenli::STOPPED)?;
            let (g, bad, cloud) = (f.groups.len(), f.bad, f.cloud);
            tx.send(Msg::Alike(f.groups));
            let mut t = if g == 0 { trf!("{n} fotoğraf arasında benzer bulunamadı", "No similar photos among {n}") } else { trf!("{n} fotoğrafta {g} benzer grup bulundu", "{g} similar groups found in {n} photos") };
            if bad > 0 {
                t += &trf!("; {bad} dosya açılamadı", "; {bad} files couldn't be opened");
            }
            if cloud > 0 {
                t += &trf!("; yalnızca bulutta duran {cloud} dosyaya bakılmadı", "; {cloud} online-only files were skipped");
            }
            Ok((t, None))
        });
    }
    pub fn on_alike(&mut self, g: Vec<Group>) {
        if g.is_empty() {
            return;
        }
        let v: Vec<PathBuf> = g.iter().flat_map(|g| g.v.iter().cloned()).collect();
        self.alike = Alike::new(g);
        let v = self.found(&v);
        // Kullanıcı bu arada fotoğraf açtıysa ekranı elinden alınmaz.
        if self.screen == Screen::View {
            self.alike_wait = true;
            return;
        }
        self.load_items(v, 0, Source::Alike);
        self.browse();
    }
    /// Arama bitince görüntüleyicide olunduğu için bekletilen sonuç.
    pub fn show_alike(&mut self) {
        self.alike_wait = false;
        let v: Vec<PathBuf> = self.alike.groups.iter().flat_map(|g| g.v.iter().cloned()).collect();
        let v = self.found(&v);
        self.load_items(v, 0, Source::Alike);
        self.browse();
    }
    pub fn alike_head(&self, g: usize) -> (String, String) {
        let Some(q) = self.alike.groups.get(g) else { return Default::default() };
        let n = self.items.iter().filter(|i| self.alike.at(&i.path) == Some(g)).count();
        let t = if q.same { trf!("Birebir aynı  ·  {n} dosya", "Identical  ·  {n} files") } else { trf!("Benzer  ·  {n} fotoğraf", "Similar  ·  {n} photos") };
        let Some(b) = q.best.as_ref().filter(|b| self.items.iter().any(|i| &i.path == *b)) else {
            return (t, if q.best.is_none() { tr("Aralarında belirgin bir fark yok", "No clear difference between them").into() } else { String::new() });
        };
        let names = [
            (SHARP, tr("daha net", "sharper")),
            (BIG, tr("çözünürlüğü daha yüksek", "higher resolution")),
            (LIGHT, tr("ışığı daha dengeli", "better exposed")),
            (STARS, tr("puanı daha yüksek", "higher rating")),
            (KEPT, tr("albümde ya da etiketli", "in an album or tagged")),
            (NAME, tr("adı ve tarihi özgün dosyaya benziyor", "name and date look like the original")),
        ];
        let why: Vec<&str> = names.iter().filter(|n| q.why & n.0 != 0).map(|n| n.1).collect();
        let why = why.join(", ");
        (t, if q.why & SOME != 0 { trf!("Öneri: {}, bazılarından {why}", "Suggested: {}, {why} than some", file_name(b)) } else { trf!("Öneri: {}, {why}", "Suggested: {}, {why}", file_name(b)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Yumuşak geçişli, tohumla değişen bir "fotoğraf"; `f` son dokunuştur.
    fn photo(seed: u32, w: u32, h: u32, f: impl Fn(f32, f32, [f32; 3]) -> [f32; 3]) -> Pix {
        let s = |k: u32| {
            let mut x = (seed as u64) << 32 | k as u64;
            for _ in 0..3 {
                x = (x ^ x >> 31).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            }
            (x >> 40) as f32 / 16_777_216.0
        };
        let mut d = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let mut c = [40.0 + 60.0 * s(1), 60.0 + 60.0 * s(2), 80.0 + 40.0 * s(3)];
                for k in 0..5 {
                    let (cx, cy, q) = (s(10 + k), s(20 + k), 0.08 + 0.2 * s(30 + k));
                    if (u - cx).powi(2) + (v - cy).powi(2) < q * q {
                        c = [250.0 * s(40 + k), 250.0 * s(50 + k), 250.0 * s(60 + k)];
                    }
                }
                let c = f(u, v, c);
                d.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
                d.push(255);
            }
        }
        Pix { w, h, data: d, opaque: true }
    }
    fn sig(p: &Pix) -> Sig {
        sign(p, (p.w, p.h), 1, 1)
    }
    fn blur(p: &Pix) -> Pix {
        let s = shrink(p, p.w / 6, p.h / 6);
        let mut d = vec![];
        for y in 0..p.h {
            for x in 0..p.w {
                let i = ((y / 6).min(s.h - 1) * s.w + (x / 6).min(s.w - 1)) as usize * 4;
                d.extend_from_slice(&s.data[i..i + 4]);
            }
        }
        // Basamaklar kenar sayılmasın diye bir kez yumuşatılır.
        let mut q = Pix { w: p.w, h: p.h, data: d, opaque: true };
        for _ in 0..3 {
            let o = q.data.clone();
            let w = p.w as usize;
            for y in 1..p.h as usize - 1 {
                for x in 1..w - 1 {
                    for k in 0..3 {
                        let at = |dx: i32, dy: i32| o[((y as i32 + dy) as usize * w + (x as i32 + dx) as usize) * 4 + k] as u32;
                        let t: u32 = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).map(|(a, b)| at(a, b)).sum();
                        q.data[(y * w + x) * 4 + k] = (t / 9) as u8;
                    }
                }
            }
        }
        q
    }
    #[test]
    fn same_shot_matches_other_photos_do_not() {
        let a = photo(7, 900, 600, |_, _, c| c);
        let near = [
            photo(7, 450, 300, |_, _, c| c),
            photo(7, 900, 600, |_, _, c| c.map(|v| v * 1.25 + 8.0)),
            photo(7, 900, 600, |u, _, c| c.map(|v| v + ((u * 7919.0).sin() * 6.0))),
            blur(&a),
        ];
        for (i, p) in near.iter().enumerate() {
            assert!(alike(&sig(&a), &sig(p)), "yakın {i}");
        }
        // 150 ilgisiz görüntünün on bir bin ikilisinden hiçbiri eşleşmez.
        let v: Vec<Sig> = (100..250).map(|s| sig(&photo(s, 360, 240, |_, _, c| c))).collect();
        for i in 0..v.len() {
            for j in 0..i {
                assert!(!alike(&v[i], &v[j]), "{i} {j}");
            }
        }
        // Dik ve yatay kadraj, renkli ve siyah beyaz ayrı tutulur.
        assert!(!alike(&sig(&a), &sig(&photo(7, 600, 900, |_, _, c| c))));
        // Düz renkler: yalnız aynı renk.
        let flat = |c: f32| sig(&photo(1, 300, 200, |_, _, _| [c, c, c]));
        assert!(alike(&flat(90.0), &flat(90.0)) && !alike(&flat(90.0), &flat(120.0)));
    }
    #[test]
    fn suggestion_has_a_reason() {
        let a = photo(7, 900, 600, |_, _, c| c);
        let one = |n: &str, p: &Pix, dim: (u32, u32), stars: u8| One { path: n.into(), sig: sign(p, dim, 1, 1), stars, kept: false };
        let (x, y) = (one("net.jpg", &a, (900, 600), 0), one("bulanık.jpg", &blur(&a), (900, 600), 0));
        assert_eq!(judge(&[&y, &x], false), (Some(1), SHARP));
        let small = one("küçük.jpg", &a, (3000, 2000), 0);
        assert_eq!(judge(&[&x, &small], false), (Some(1), BIG));
        assert_eq!(judge(&[&x, &one("ikiz.jpg", &a, (900, 600), 0)], false), (None, 0));
        // Üç net, bir bulanık: bulanık olan gözden kaçmaz.
        let (p, q) = (one("p.jpg", &a, (900, 600), 0), one("q.jpg", &a, (900, 600), 0));
        let (b, w) = judge(&[&y, &x, &p, &q], false);
        assert!(b != Some(0) && w == SHARP | SOME);
        // Kullanıcının puanı küçük teknik farklardan önce gelir.
        assert_eq!(judge(&[&x, &one("sevilen.jpg", &a, (900, 600), 4)], false), (Some(1), STARS));
        let k = |n: &str, t: u64| One { path: n.into(), sig: Sig { time: t, ..x.sig.clone() }, stars: 0, kept: false };
        assert_eq!(judge(&[&k("IMG_1 (1).jpg", 5), &k("IMG_1 - Kopya.jpg", 4), &k("IMG_1.jpg", 9)], true), (Some(2), NAME));
    }
    #[test]
    fn whole_search_with_cache_and_stop() {
        let d = std::env::temp_dir().join(format!("better-benzer-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let save = |n: &str, p: &Pix| {
            let q = d.join(n);
            let b: Vec<u8> = [b"P6 ".to_vec(), format!("{} {} 255\n", p.w, p.h).into_bytes(), p.data.chunks(4).flat_map(|c| [c[2], c[1], c[0]]).collect()].concat();
            std::fs::write(&q, b).unwrap();
            q
        };
        let a = photo(7, 700, 480, |_, _, c| c);
        let v = [save("a.ppm", &a), save("a (1).ppm", &a), save("b.ppm", &photo(9, 700, 480, |_, _, c| c)), save("c.ppm", &blur(&photo(9, 700, 480, |_, _, c| c))), save("d.ppm", &photo(55, 700, 480, |_, _, c| c)), save("bozuk.ppm", &Pix { w: 1, h: 1, data: vec![0; 4], opaque: true })];
        std::fs::write(&v[5], b"P6 bozuk").unwrap();
        let want = || v.iter().map(|p| (p.clone(), std::fs::metadata(p).unwrap().len(), 3, Kind::Other, 0, false)).collect::<Vec<Want>>();
        let c = d.join("c.tsv");
        assert!(find(want(), &c, &|| true, &|_| {}).is_none());
        let f = find(want(), &c, &|| false, &|_| {}).unwrap();
        assert_eq!((f.groups.len(), f.bad, f.cloud), (2, 1, 0));
        assert_eq!((f.groups[0].same, f.groups[0].best.as_ref(), f.groups[0].why), (true, Some(&v[0]), NAME));
        assert_eq!((f.groups[1].same, f.groups[1].best.as_ref(), f.groups[1].why), (false, Some(&v[2]), SHARP));
        // Önbellek yazıldığı gibi okunur.
        let m = read_cache(&c);
        assert_eq!(m.len(), 5);
        write_cache(&c, &m);
        assert!(read_cache(&c) == m);
        // Aynı boyda ama içeriği farklı dosya "birebir aynı" sayılmaz.
        let mut b = std::fs::read(&v[1]).unwrap();
        *b.last_mut().unwrap() ^= 1;
        std::fs::write(&v[1], b).unwrap();
        assert!(!find(want(), &c, &|| false, &|_| {}).unwrap().groups.iter().any(|g| g.same));
        let mut al = Alike::new(f.groups);
        al.moved(&[(v[2].clone(), "D:\\yeni.jpg".into())]);
        assert!(al.best(Path::new("D:\\yeni.jpg")) && al.at(&v[2]).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
