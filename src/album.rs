//! Kitaplık: çekim tarihi dizini, zaman çizelgesi, albümler, etiketler ve arama.
//! Dosyalar yerinde kalır; albüm ve etiketler yalnızca Better'ın ayar klasöründe tutulur.
use crate::app::*;
use crate::dil::tr;
use crate::dosya::{Step, Undo};
use crate::formats::Kind;
use crate::home::{Card, Go};
use crate::icons;
use crate::items::*;
use crate::loader::*;
use crate::trf;
use crate::util::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Al {
    /// Bütün fotoğraf ve videolar, çekim tarihine göre.
    Time,
    /// Albüm (`false`) ya da etiket (`true`).
    Open(bool, String),
    New,
    Toggle(String),
    Tags,
    Rename,
    Drop,
    /// Arama kutusuna süzgeç ekler ya da çıkarır.
    Filter(String),
    /// Aynı ve benzer fotoğrafları arar.
    Alike,
    /// Bir benzer grubunu yan yana açar.
    Side(usize),
    /// Çizelgede bir günün, benzerlerde bir grubun bütün dosyalarını seçer ya da bırakır.
    Section(i64),
    Stop,
}

// ---------------------------------------------------------------- tarih

/// 1970'ten bu yana gün (Gregoryen).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
pub fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
const DAY: i64 = 86_400;
fn valid(y: i64, m: i64, d: i64) -> bool {
    (1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) && civil(days(y, m, d)) == (y, m, d)
}
/// Dosya tarihi, yerel saatle.
fn local(t: SystemTime) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else { return 0 };
    let ticks = d.as_secs() * 10_000_000 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut a, mut b) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut a);
        let _ = SystemTimeToTzSpecificLocalTime(None, &a, &mut b);
    }
    if b.wYear == 0 {
        return 0;
    }
    days(b.wYear as i64, b.wMonth as i64, b.wDay as i64) * DAY + b.wHour as i64 * 3600 + b.wMinute as i64 * 60 + b.wSecond as i64
}
/// "2024:05:01 14:03:22" → yerel saniye. Boş bırakılmış tarihler (0000:00:00) sayılmaz.
fn exif_time(s: &str) -> Option<i64> {
    let c: Vec<i64> = s.trim_matches(['\0', ' ']).split([':', ' ', '-', 'T', '.']).take(6).filter_map(|x| x.parse().ok()).collect();
    if c.len() < 3 || c[0] < 1826 || !valid(c[0], c[1], c[2]) {
        return None;
    }
    let g = |i: usize, m: i64| c.get(i).copied().filter(|v| (0..m).contains(v)).unwrap_or(0);
    Some(days(c[0], c[1], c[2]) * DAY + g(3, 24) * 3600 + g(4, 60) * 60 + g(5, 60))
}
fn month(m: i64) -> &'static str {
    let t = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
    let e = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    (if crate::dil::en() { e } else { t })[(m.clamp(1, 12) - 1) as usize]
}
fn month_name(at: i64) -> String {
    let (y, m, _) = civil(at.div_euclid(DAY));
    format!("{} {y}", month(m))
}
fn day_name(at: i64, today: i64) -> String {
    let d = at.div_euclid(DAY);
    let (y, m, n) = civil(d);
    let w = (d + 3).rem_euclid(7) as usize; // 1970-01-01 perşembe
    let g = if crate::dil::en() { ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] } else { ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar"] }[w];
    match today.div_euclid(DAY) - d {
        0 => trf!("Bugün, {n} {}", "Today, {n} {}", month(m)),
        1 => trf!("Dün, {n} {}", "Yesterday, {n} {}", month(m)),
        _ => format!("{n} {} {y} {g}", month(m)),
    }
}

// ---------------------------------------------------------------- çekim dizini

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    size: u64,
    time: u64,
    /// Yerel çekim zamanı (saniye); bilinmiyorsa 0.
    pub at: i64,
    pub cam: Arc<str>,
}
pub type Shots = HashMap<PathBuf, Shot>;
type Want = (PathBuf, u64, u64, Kind);
fn secs(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn has_shot(k: Kind) -> bool {
    matches!(k, Kind::Jpeg | Kind::Png | Kind::Webp | Kind::Heif | Kind::Raw | Kind::Tiff)
}
/// Yalnızca bulutta duran dosyaya bakmak onu indirtir.
pub fn in_cloud(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p).map_or(true, |m| m.file_attributes() & (0x40_0000 | 0x4_0000 | 0x1000) != 0)
}
/// Tarih ve makine; dosyanın yalnız başı okunur.
fn peek(p: &Path, k: Kind) -> (i64, String) {
    use std::io::{Read, Seek};
    let Ok(mut f) = std::fs::File::open(p) else { return (0, String::new()) };
    let mut b = Vec::new();
    let _ = (&mut f).take(256 << 10).read_to_end(&mut b);
    let get = |e: exif::Exif| {
        let text = |t| e.get_field(t, exif::In::PRIMARY).and_then(|f| match &f.value {
            exif::Value::Ascii(v) => v.first().map(|b| String::from_utf8_lossy(b).trim_matches(['\0', ' ']).to_string()),
            _ => None,
        });
        let at = [exif::Tag::DateTimeOriginal, exif::Tag::DateTimeDigitized].into_iter().find_map(|t| exif_time(&text(t)?)).unwrap_or(0);
        let (mk, md) = (text(exif::Tag::Make).unwrap_or_default(), text(exif::Tag::Model).unwrap_or_default());
        let first = mk.split(' ').next().unwrap_or("").to_lowercase();
        let cam = if md.to_lowercase().starts_with(&first) { md } else { format!("{mk} {md}") };
        (at, cam.trim().replace(['\t', '\n', '\r'], " "))
    };
    let r = crate::decode::read_exif(&b).map(get).unwrap_or_default();
    // Bu türlerde bilgi dosyanın sonunda olabilir; okuyucu yalnız gereken yere atlar.
    if r == (0, String::new()) && matches!(k, Kind::Heif | Kind::Webp | Kind::Png) && f.rewind().is_ok() {
        let mut x = exif::Reader::new();
        x.continue_on_error(true);
        return x.read_from_container(&mut std::io::BufReader::new(f)).ok().map(get).unwrap_or_default();
    }
    r
}
const KEEP: usize = 60_000;
fn read_shots(f: &Path) -> Shots {
    let one = |l: &str| {
        let c: Vec<&str> = l.split('\t').collect();
        (c.len() == 5).then(|| Some((PathBuf::from(c[0]), Shot { size: c[1].parse().ok()?, time: c[2].parse().ok()?, at: c[3].parse().ok()?, cam: c[4].into() }))).flatten()
    };
    std::fs::read_to_string(f).unwrap_or_default().lines().filter_map(one).collect()
}
/// Yeni ve değişmiş fotoğrafların tarihini okur. Bulunanlar parça parça bildirilir; durdurulursa o ana dek okunan saklanır.
fn index(want: Vec<Want>, cache: &Path, stop: &AtomicBool, tell: &dyn Fn(Shots, usize, usize)) {
    let mut all = read_shots(cache);
    let fresh = |s: &Shots, w: &Want| s.get(&w.0).is_some_and(|s| s.size == w.1 && s.time == w.2);
    let known: Shots = want.iter().filter(|w| fresh(&all, w)).map(|w| (w.0.clone(), all[&w.0].clone())).collect();
    let todo: Vec<Want> = want.iter().filter(|w| has_shot(w.3) && !fresh(&known, w)).cloned().collect();
    let n = todo.len();
    tell(known, 0, n);
    let (mut done, mut saved) = (0, 0);
    let save = |all: &mut Shots| {
        if all.len() > KEEP {
            let now: HashSet<&PathBuf> = want.iter().map(|w| &w.0).collect();
            let extra: Vec<PathBuf> = all.keys().filter(|k| !now.contains(k)).take(all.len() - KEEP).cloned().collect();
            extra.iter().for_each(|k| drop(all.remove(k)));
        }
        let t: String = all.iter().map(|(p, s)| format!("{}\t{}\t{}\t{}\t{}\n", p.display(), s.size, s.time, s.at, s.cam)).collect();
        let _ = write_atomic(cache, t.as_bytes());
    };
    for part in todo.chunks(256) {
        if stop.load(SeqCst) {
            break;
        }
        // Dört iş parçacığı: diskteki bekleme üst üste biner, işlemci boş kalır.
        let q = part.len().div_ceil(4);
        let got: Vec<(PathBuf, Shot)> = std::thread::scope(|s| {
            let h: Vec<_> = part
                .chunks(q)
                .map(|c| {
                    s.spawn(move || {
                        low();
                        c.iter()
                            .map_while(|w| {
                                if stop.load(SeqCst) {
                                    return None;
                                }
                                let r = std::panic::catch_unwind(|| if in_cloud(&w.0) { (0, String::new()) } else { peek(&w.0, w.3) }).unwrap_or_default();
                                Some((w.0.clone(), Shot { size: w.1, time: w.2, at: r.0, cam: r.1.as_str().into() }))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            h.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        done += got.len();
        all.extend(got.iter().cloned());
        tell(got.into_iter().collect(), done, n);
        if done - saved >= 8000 {
            save(&mut all);
            saved = done;
        }
    }
    if done > saved {
        save(&mut all);
    }
}
pub fn low() {
    use windows::Win32::System::Threading::*;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}

// ---------------------------------------------------------------- albüm ve etiketler

/// (etiket mi, ad)
pub type Key = (bool, String);
#[derive(Debug, Clone, PartialEq)]
pub enum Put {
    /// Albümün bütün içeriği; `None` albümü kaldırır.
    Set(Option<Vec<PathBuf>>),
    Add(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
}
fn put(m: &mut Map, k: &Key, p: &Put) {
    match p {
        Put::Set(Some(l)) => drop(m.insert(k.clone(), l.clone())),
        Put::Set(None) => drop(m.remove(k)),
        Put::Add(v) => {
            let l = m.entry(k.clone()).or_default();
            let have: HashSet<PathBuf> = l.iter().cloned().collect();
            l.extend(v.iter().filter(|p| !have.contains(*p)).cloned());
        }
        Put::Cut(v) => {
            let out: HashSet<&PathBuf> = v.iter().collect();
            if let Some(l) = m.get_mut(k) {
                l.retain(|p| !out.contains(p));
            }
        }
    }
}
type Map = BTreeMap<Key, Vec<PathBuf>>;
pub struct Shelf {
    file: PathBuf,
    pub m: Map,
    /// Kayıt açılışta okunamadı: `m` eksik.
    blind: bool,
}
impl Shelf {
    pub fn load(dir: &Path) -> Shelf {
        let file = dir.join("etiketler.tsv");
        let r = Self::read(&file);
        Shelf { blind: r.is_err(), m: r.map(|r| r.0).unwrap_or_default(), file }
    }
    /// Tanınmayan satırlar (yeni sürümden) ayrıca döner ve yazarken korunur.
    fn read(f: &Path) -> io::Result<(Map, Vec<String>)> {
        let (mut m, mut rest) = (Map::new(), vec![]);
        for l in crate::guvenli::read_text(f)?.lines().filter(|l| !l.is_empty()) {
            let c: Vec<&str> = l.splitn(3, '\t').collect();
            match c[..] {
                [t @ ("album" | "etiket"), n, p] if !n.is_empty() => {
                    let v = m.entry((t == "etiket", n.to_string())).or_default();
                    if !p.is_empty() {
                        v.push(PathBuf::from(p));
                    }
                }
                _ => rest.push(l.to_string()),
            }
        }
        Ok((m, rest))
    }
    /// Değişiklik diskteki güncel kayda uygulanır; okunamıyor ya da yazılamıyorsa hiçbir şey değişmez.
    pub fn edit(&mut self, f: impl FnOnce(&mut Map)) -> io::Result<()> {
        crate::guvenli::locked("etiketler", || {
            let (mut m, rest) = Self::read(&self.file)?;
            f(&mut m);
            // Boş albüm kalır, kullanılmayan etiket kalmaz.
            m.retain(|k, v| !k.0 || !v.is_empty());
            let mut s = String::new();
            for ((tag, n), v) in &m {
                let t = if *tag { "etiket" } else { "album" };
                if v.is_empty() {
                    s += &format!("{t}\t{n}\t\n");
                }
                v.iter().for_each(|p| s += &format!("{t}\t{n}\t{}\n", p.display()));
            }
            rest.iter().for_each(|l| s += &format!("{l}\n"));
            let _ = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")));
            write_atomic(&self.file, s.as_bytes())?;
            (self.m, self.blind) = (m, false);
            Ok(())
        })
    }
    pub fn names(&self, tag: bool) -> impl Iterator<Item = &String> {
        self.m.keys().filter(move |k| k.0 == tag).map(|k| &k.1)
    }
    /// Dosyanın albüm ya da etiketleri.
    pub fn of(&self, tag: bool, p: &Path) -> Vec<&str> {
        self.m.iter().filter(|(k, v)| k.0 == tag && v.iter().any(|x| x == p)).map(|(k, _)| k.1.as_str()).collect()
    }
    fn knows(&self, p: &Path) -> bool {
        self.blind || self.m.values().any(|v| v.iter().any(|x| x == p))
    }
    /// Dosyaların bulunduğu yerler; silme geri alınınca aynı albümlere dönerler.
    pub fn places(&self, v: &[PathBuf]) -> Vec<(Key, PathBuf)> {
        let set: HashSet<&PathBuf> = v.iter().collect();
        self.m.iter().flat_map(|(k, l)| l.iter().filter(|p| set.contains(p)).map(|p| (k.clone(), p.clone()))).collect()
    }
    pub fn gone(&mut self, v: &HashSet<PathBuf>) {
        if self.m.values().flatten().any(|p| v.contains(p)) {
            let _ = self.edit(|m| m.values_mut().for_each(|l| l.retain(|p| !v.contains(p))));
        }
    }
    /// Taşınan dosyalar albüm ve etiketlerinde yeni yerleriyle kalır.
    pub fn moved(&mut self, v: &[(PathBuf, PathBuf)]) -> io::Result<()> {
        if !v.iter().any(|m| self.knows(&m.0)) {
            return Ok(());
        }
        let to: HashMap<&PathBuf, &PathBuf> = v.iter().map(|(a, b)| (a, b)).collect();
        self.edit(|m| m.values_mut().flatten().for_each(|p| if let Some(b) = to.get(p) { *p = (*b).clone() }))
    }
}

// ---------------------------------------------------------------- arama

/// Aksan ve büyük/küçük harf farkı aramayı engellemez: "dogum" "Doğum"u bulur.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| if matches!(c, 'İ' | 'I' | 'ı') { 'i'.to_lowercase() } else { c.to_lowercase() })
        .map(|c| match c {
            'ğ' => 'g',
            'ş' => 's',
            'ç' => 'c',
            'ö' => 'o',
            'ü' => 'u',
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            c => c,
        })
        .collect()
}
#[derive(Debug, PartialEq, Clone)]
pub enum Term {
    Text(String),
    Cam(String),
    /// [baş, son) yerel saniye.
    Date(i64, i64),
    Stars(u8),
    Kind(String),
    Tag(String),
    Album(String),
}
fn span(s: &str) -> Option<(i64, i64)> {
    if let Some((a, b)) = s.split_once("..") {
        return Some((if a.is_empty() { i64::MIN } else { span(a)?.0 }, if b.is_empty() { i64::MAX } else { span(b)?.1 }));
    }
    let mut c: Vec<i64> = s.split(['-', '.', '/']).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    // 12.05.2024 ve 05.2024 de yazılabilir.
    if c.len() > 1 && c[0] < 32 {
        c.reverse();
    }
    let ok = |y, m, d| valid(y, m, d).then(|| days(y, m, d) * DAY);
    match c[..] {
        [y] => Some((ok(y, 1, 1)?, ok(y + 1, 1, 1)?)),
        [y, m] => Some((ok(y, m, 1)?, if m == 12 { ok(y + 1, 1, 1)? } else { ok(y, m + 1, 1)? })),
        [y, m, d] => ok(y, m, d).map(|t| (t, t + DAY)),
        _ => None,
    }
}
/// Sözcükler ayrı ayrı aranır, hepsi uymalıdır; tırnak içi tek sözcük sayılır. `kamera:`, `tarih:`, `puan:`, `tür:`, `etiket:`, `albüm:` süzer.
pub fn parse(q: &str) -> Vec<Term> {
    let (mut v, mut w, mut quoted) = (vec![], String::new(), false);
    for c in q.chars().chain([' ']) {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !w.is_empty() {
                    v.push(term(&std::mem::take(&mut w)));
                }
            }
            c => w.push(c),
        }
    }
    if !w.trim().is_empty() {
        v.push(term(w.trim())); // kapanmamış tırnak
    }
    v
}
fn term(w: &str) -> Term {
    let f = fold(w);
    if let Some((k, x)) = f.split_once(':').filter(|t| !t.1.is_empty()) {
        let x = x.to_string();
        match k {
            "kamera" | "makine" | "camera" => return Term::Cam(x),
            "tarih" | "date" => {
                if let Some((a, b)) = span(&x) {
                    return Term::Date(a, b);
                }
            }
            "puan" | "yildiz" | "rating" | "stars" => {
                if let Some(n) = x.parse().ok().filter(|n| *n <= 5) {
                    return Term::Stars(n);
                }
            }
            "tur" | "type" => return Term::Kind(x),
            "etiket" | "tag" => return Term::Tag(x),
            "album" => return Term::Album(x),
            _ => {}
        }
    }
    Term::Text(f)
}
/// Aramanın baktığı bilgiler.
pub struct Facts<'a> {
    pub name: &'a str,
    pub ext: &'a str,
    pub kind: Kind,
    pub at: i64,
    pub cam: &'a str,
    pub stars: u8,
    pub tags: &'a [String],
    pub albums: &'a [String],
}
pub fn hits(q: &[Term], f: &Facts) -> bool {
    let any = |v: &[String], s: &str| v.iter().any(|t| t.contains(s));
    q.iter().all(|t| match t {
        Term::Text(s) => fold(f.name).contains(s.as_str()) || fold(f.cam).contains(s.as_str()) || any(f.tags, s) || any(f.albums, s),
        Term::Cam(s) => fold(f.cam).contains(s.as_str()),
        Term::Date(a, b) => f.at != 0 && f.at >= *a && f.at < *b,
        Term::Stars(n) => f.stars >= *n,
        Term::Kind(s) => match s.as_str() {
            "video" => f.kind == Kind::Video,
            "foto" | "fotograf" | "photo" => f.kind.is_image() && !f.kind.paged(),
            "muzik" | "ses" | "music" | "audio" => f.kind == Kind::Audio,
            "belge" | "document" => f.kind.paged(),
            "raw" => f.kind == Kind::Raw,
            s => fold(f.ext) == s || s == "jpg" && f.kind == Kind::Jpeg || fold(f.kind.label()) == s,
        },
        Term::Tag(s) => any(f.tags, s),
        Term::Album(s) => any(f.albums, s),
    })
}

// ---------------------------------------------------------------- uygulama

pub struct Book {
    pub shots: Shots,
    pub shelf: Shelf,
    stop: Option<Arc<AtomicBool>>,
    /// (okunan, toplam)
    pub prog: (usize, usize),
    /// Tarama sürerken istenen yeni liste.
    next: Option<Vec<Want>>,
    /// Son taranan liste; aynısı boşuna yeniden taranmaz.
    last: u64,
}
impl Book {
    pub fn new(dir: &Path) -> Book {
        Book { shots: Shots::new(), shelf: Shelf::load(dir), stop: None, prog: (0, 0), next: None, last: 0 }
    }
    pub fn busy(&self) -> bool {
        self.stop.is_some()
    }
    pub fn taken(&self, i: &Item) -> i64 {
        self.shots.get(&i.path).filter(|s| s.at != 0 && s.size == i.size).map_or_else(|| local(i.time), |s| s.at)
    }
}
impl App {
    // ------------------------------------------------------------ çekim dizini
    /// Tarih ya da makineyle aranacaksa kitaplık dışındaki klasörün de tarihleri okunur.
    pub fn dates_here(&mut self) {
        let v = std::mem::take(&mut self.items);
        self.index_shots(&v);
        self.items = v;
    }
    pub fn index_shots(&mut self, v: &[Item]) {
        let want: Vec<Want> = v.iter().filter(|i| !i.url && has_shot(i.kind)).map(|i| (i.path.clone(), i.size, secs(i.time), i.kind)).collect();
        let h = hash(&want.iter().map(|w| (&w.0, w.1, w.2)).collect::<Vec<_>>());
        if want.is_empty() || h == self.book.last {
            return;
        }
        self.book.last = h;
        if self.book.busy() {
            self.book.next = Some(want);
            return;
        }
        self.run_index(want);
    }
    fn run_index(&mut self, want: Vec<Want>) {
        let stop = Arc::new(AtomicBool::new(false));
        (self.book.stop, self.book.prog) = (Some(stop.clone()), (0, 0));
        let (tx, cache) = (self.tx.clone(), self.st.path.with_file_name("cekim.tsv"));
        std::thread::spawn(move || {
            low();
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| index(want, &cache, &stop, &|s, a, b| tx.send(Msg::Shots(s, a, b)))));
            tx.send(Msg::ShotsDone);
        });
    }
    pub fn on_shots(&mut self, s: Shots, done: usize, all: usize) {
        self.book.prog = (done, all);
        if self.book.shots.len() + s.len() > KEEP * 2 {
            self.book.shots.clear();
        }
        self.book.shots.extend(s);
        // Önbellekten gelenler hemen sıralanır; yenileri okunurken liste oynamasın diye en sonda.
        if done == 0 {
            self.time_again();
        }
    }
    pub fn on_shots_done(&mut self) {
        self.book.stop = None;
        if let Some(w) = self.book.next.take() {
            self.run_index(w);
        }
        self.time_again();
    }
    /// Zaman çizelgesi açıksa yeni tarihlerle yeniden dizilir.
    fn time_again(&mut self) {
        self.home.dirty = true;
        if self.source == Source::Time && self.screen == Screen::Browse {
            self.resort_time();
        }
        if self.screen == Screen::Home {
            self.build_rows();
        }
    }
    fn resort_time(&mut self) {
        let cur = self.items.get(self.home.sel).map(|i| i.path.clone());
        let v = std::mem::take(&mut self.items);
        self.items = self.by_time(v);
        self.home.sel = cur.and_then(|c| self.items.iter().position(|i| i.path == c)).unwrap_or(0);
        self.idx = self.home.sel;
    }
    pub fn by_time(&self, v: Vec<Item>) -> Vec<Item> {
        let mut k: Vec<(i64, Item)> = v.into_iter().map(|i| (self.book.taken(&i), i)).collect();
        k.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
        k.into_iter().map(|x| x.1).collect()
    }
    /// Zaman çizelgesinde ay (yan bölüm).
    pub fn month_of(&self, i: &Item) -> String {
        month_name(self.book.taken(i))
    }
    /// Izgarada başlık açan bölüm: çizelgede gün, benzerlerde grup.
    pub fn section(&self, i: usize) -> Option<i64> {
        match &self.source {
            Source::Time => Some(self.book.taken(self.items.get(i)?).div_euclid(DAY)),
            Source::Alike => self.alike.at(&self.items.get(i)?.path).map(|g| g as i64),
            _ => None,
        }
    }
    /// Başlık, soluk açıklama, tıklanınca ne olacağı ve eylemi.
    pub fn section_name(&self, k: i64) -> (String, String, &'static str, Act) {
        match &self.source {
            Source::Alike => {
                let (a, b) = self.alike_head(k as usize);
                (a, b, tr("Yan yana aç", "Open side by side"), Act::Al(Al::Side(k as usize)))
            }
            _ => (day_name(k * DAY, local(SystemTime::now())), String::new(), tr("Seç", "Select"), Act::Al(Al::Section(k))),
        }
    }

    // ------------------------------------------------------------ arama
    /// Aramaya uyan öğe mi? Etiket ve albüm adları bir kez hazırlanır.
    pub fn searcher(&self) -> impl Fn(&App, &Item) -> bool {
        let q = parse(&self.home.query.text);
        let mut m: HashMap<PathBuf, [Vec<String>; 2]> = HashMap::new();
        if !q.is_empty() {
            for ((tag, n), v) in &self.book.shelf.m {
                v.iter().for_each(|p| m.entry(p.clone()).or_default()[*tag as usize].push(fold(n)));
            }
        }
        move |s: &App, i: &Item| {
            if q.is_empty() {
                return true;
            }
            let none = [vec![], vec![]];
            let g = m.get(&i.path).unwrap_or(&none);
            let cam = s.book.shots.get(&i.path).map_or("", |s| &s.cam);
            let at = if q.iter().any(|t| matches!(t, Term::Date(..))) && !i.url { s.book.taken(i) } else { 0 };
            hits(&q, &Facts { name: &i.title, ext: &ext_of(&i.path), kind: i.kind, at, cam, stars: s.rates.get(&i.path), tags: &g[1], albums: &g[0] })
        }
    }
    /// Süzgeç menüsü: listedeki yıllar, makineler, etiketler.
    pub fn filters(&self) -> Vec<(String, Act, bool)> {
        let (mut y, mut c): (BTreeMap<i64, usize>, HashMap<&str, usize>) = Default::default();
        for i in self.items.iter().filter(|i| !i.url) {
            *y.entry(civil(self.book.taken(i).div_euclid(DAY)).0).or_default() += 1;
            if let Some(s) = self.book.shots.get(&i.path).filter(|s| !s.cam.is_empty()) {
                *c.entry(&s.cam).or_default() += 1;
            }
        }
        let mut cams: Vec<_> = c.into_iter().collect();
        cams.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let (kd, kc, kt) = (tr("tarih", "date"), tr("kamera", "camera"), tr("etiket", "tag"));
        let mine: HashSet<&PathBuf> = self.items.iter().map(|i| &i.path).collect();
        let tags = self.book.shelf.m.iter().filter(|(k, v)| k.0 && v.iter().any(|p| mine.contains(p))).map(|(k, _)| k.1.clone());
        let q = &self.home.query.text;
        let mk = |l: String, t: String| {
            let on = q.contains(&t);
            (l, Act::Al(Al::Filter(t)), on)
        };
        let mut v: Vec<(String, Act, bool)> = vec![];
        if y.len() > 1 {
            v.extend(y.keys().rev().take(8).map(|y| mk(y.to_string(), format!("{kd}:{y}"))));
        }
        v.extend(cams.iter().take(8).map(|(n, _)| mk(n.to_string(), format!("{kc}:\"{n}\""))));
        v.extend(tags.take(8).map(|n| mk(format!("# {n}"), format!("{kt}:\"{n}\""))));
        v
    }

    // ------------------------------------------------------------ menüler ve kartlar
    pub fn shelf_row(&self) -> Vec<Card> {
        let c = |title: String, sub: String, thumb: String, icon, kind, a| Card { title, sub, thumb, icon, kind, prog: 0.0, go: Go::Do(Act::Al(a)) };
        let n = self.home.lib.photos.len() + self.home.lib.videos.len();
        let count = |n: usize| trf!("{n} öğe", "{n} items");
        let mut v = vec![];
        if n > 0 {
            v.push(c(tr("Zaman çizelgesi", "Timeline").into(), count(n), String::new(), icons::CALENDAR, Kind::Playlist, Al::Time));
        }
        for ((tag, n), l) in self.book.shelf.m.iter().filter(|(k, _)| !k.0).chain(self.book.shelf.m.iter().filter(|(k, _)| k.0)) {
            let thumb = l.first().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let kind = l.first().map_or(Kind::Playlist, |p| crate::formats::kind_of(p));
            v.push(c(if *tag { format!("# {n}") } else { n.clone() }, count(l.len()), thumb, if *tag { icons::TAG } else { icons::ALBUM }, kind, Al::Open(*tag, n.clone())));
        }
        if self.home.lib.photos.len() > 1 {
            v.push(c(tr("Benzer fotoğraflar", "Similar photos").into(), tr("Aynı ve benzerleri bul", "Find identical and similar").into(), String::new(), icons::STACK, Kind::Playlist, Al::Alike));
        }
        v.push(c(tr("Yeni albüm", "New album").into(), tr("Dosyalar yerinde kalır", "Files stay where they are").into(), String::new(), icons::PLUS, Kind::Unknown, Al::New));
        v
    }
    /// "Albüme ekle" menüsü: (ad, eylem, hepsi içinde mi)
    pub fn album_menu(&mut self) -> Vec<(String, Act, bool)> {
        let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
        let on = |l: &Vec<PathBuf>| !v.is_empty() && v.iter().all(|p| l.contains(p));
        self.book.shelf.m.iter().filter(|(k, _)| !k.0).take(20).map(|(k, l)| (k.1.clone(), Act::Al(Al::Toggle(k.1.clone())), on(l))).collect()
    }

    // ------------------------------------------------------------ komutlar
    pub fn al(&mut self, a: Al) {
        match a {
            Al::Time => {
                let l = &self.home.lib;
                let v: Vec<Item> = l.photos.iter().chain(&l.videos).cloned().collect();
                if v.is_empty() {
                    return self.say(if self.home.scanning { tr("Kitaplık hazırlanıyor, birazdan yeniden deneyin", "The library is being prepared, try again shortly") } else { tr("Kitaplıkta fotoğraf ya da video yok", "There are no photos or videos in the library") });
                }
                let v = self.by_time(v);
                self.open_shelf(v, Source::Time);
            }
            Al::Open(tag, n) => {
                let Some(v) = self.book.shelf.m.get(&(tag, n.clone())) else { return };
                let all = v.len();
                let v = self.found(v);
                let lost = all - v.len();
                if v.is_empty() && lost > 0 {
                    return self.oops(trf!("“{n}” içindeki {lost} dosya yerinde bulunamadı; sürücü bağlı olmayabilir", "The {lost} files in “{n}” couldn't be found; the drive may be disconnected"));
                }
                let v = if tag { self.by_time(v) } else { v };
                self.open_shelf(v, if tag { Source::Tag(n) } else { Source::Album(n) });
                if lost > 0 {
                    self.say(trf!("{lost} dosya yerinde bulunamadı", "{lost} files couldn't be found"));
                }
            }
            Al::New => self.ask_name_of(Ask::Album, String::new()),
            Al::Tags => {
                let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
                if v.is_empty() {
                    return self.say(tr("Önce dosya seçin", "Select files first"));
                }
                let t = self.common_tags(&v).join(", ");
                self.ask_name_of(Ask::Tags, t);
            }
            Al::Toggle(n) => {
                let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
                if v.is_empty() {
                    return self.say(tr("Önce dosya seçin", "Select files first"));
                }
                let inside = |l: &Vec<PathBuf>| v.iter().all(|p| l.contains(p));
                let out = self.book.shelf.m.get(&(false, n.clone())).is_some_and(inside);
                self.shelve(&[(n, !out)], false, &v);
            }
            Al::Rename => {
                if let Some(k) = self.shelf_key() {
                    self.ask_name_of(Ask::AlbumName, k.1);
                }
            }
            Al::Drop => {
                let Some(k) = self.shelf_key() else { return };
                let was = self.book.shelf.m.get(&k).cloned();
                if let Err(e) = self.book.shelf.edit(|m| drop(m.remove(&k))) {
                    return self.shelf_failed(e);
                }
                self.keep_undo(if k.0 { tr("Etiketi silme", "Delete tag") } else { tr("Albümü silme", "Delete album") }, vec![Step::Shelf(k.clone(), Put::Set(was))]);
                self.go_home();
                self.act(Act::HomeTab(2));
                self.say(if k.0 { trf!("“{}” etiketi silindi, dosyalar yerinde duruyor", "Tag “{}” deleted; the files stay where they are", k.1) } else { trf!("“{}” albümü silindi, dosyalar yerinde duruyor", "Album “{}” deleted; the files stay where they are", k.1) });
                self.offer_undo();
            }
            Al::Filter(t) => {
                let q = &mut self.home.query;
                q.text = if q.text.contains(&t) { q.text.replace(&t, "") } else { format!("{} {t}", q.text) };
                q.text = q.text.split_whitespace().collect::<Vec<_>>().join(" ");
                q.caret = q.text.chars().count();
                q.all = false;
                self.home.search_on = !q.text.is_empty();
                self.home.dirty = true;
            }
            Al::Alike => self.find_alike(),
            Al::Side(g) => {
                let v: Vec<usize> = self.home.vis.iter().copied().filter(|i| self.alike.at(&self.items[*i].path) == Some(g)).take(4).collect();
                self.compare_these(v);
            }
            Al::Section(k) => {
                let v: Vec<PathBuf> = self.home.vis.iter().filter(|i| self.section(**i) == Some(k)).map(|i| self.items[*i].path.clone()).collect();
                if v.iter().all(|p| self.home.sels.contains(p)) {
                    self.home.sels.retain(|p| !v.contains(p));
                } else {
                    self.home.sels.extend(v);
                }
            }
            Al::Stop => {
                if self.home.scanning {
                    self.home.stop.store(true, SeqCst);
                    self.home.again = false;
                    self.say(tr("Klasör taraması durduruldu", "Folder scan stopped"));
                }
                if let Some(s) = &self.book.stop {
                    s.store(true, SeqCst);
                    (self.book.next, self.book.last) = (None, 0);
                    self.say(tr("Tarih taraması durduruldu; okunmayanlar dosya tarihiyle gösterilir", "Date scan stopped; the rest are shown by file date"));
                }
            }
        }
    }
    /// Yerinde duran dosyalar; kitaplığın bildiklerine diskte yeniden bakılmaz.
    pub fn found(&self, v: &[PathBuf]) -> Vec<Item> {
        let l = &self.home.lib;
        let want: HashSet<&PathBuf> = v.iter().collect();
        let m: HashMap<&PathBuf, &Item> = l.photos.iter().chain(&l.videos).chain(&l.music).chain(&l.docs).filter(|i| want.contains(&i.path)).map(|i| (&i.path, i)).collect();
        v.iter().filter_map(|p| m.get(p).map(|i| (*i).clone()).or_else(|| p.exists().then(|| Item::known(p)))).collect()
    }
    fn open_shelf(&mut self, v: Vec<Item>, s: Source) {
        self.index_shots(&v);
        self.load_items(v, 0, s);
        self.browse();
    }
    pub fn shelf_key(&self) -> Option<Key> {
        match &self.source {
            Source::Album(n) => Some((false, n.clone())),
            Source::Tag(n) => Some((true, n.clone())),
            _ => None,
        }
    }
    fn shelf_failed(&mut self, e: io::Error) {
        self.oops(trf!("Albüm ve etiketler kaydedilemedi: {e}", "Albums and tags couldn't be saved: {e}"));
    }
    fn keep_undo(&mut self, what: &str, steps: Vec<Step>) {
        self.undos.push(Undo { what: what.into(), steps });
    }
    fn offer_undo(&mut self) {
        if let Some(t) = self.toast.as_mut() {
            t.undo = true;
        }
    }
    fn common_tags(&self, v: &[PathBuf]) -> Vec<String> {
        self.book.shelf.m.iter().filter(|(k, l)| k.0 && v.iter().all(|p| l.contains(p))).map(|(k, _)| k.1.clone()).collect()
    }
    /// Dosyaları verilen albüm ya da etiketlere ekler (`true`) ya da çıkarır.
    fn shelve(&mut self, names: &[(String, bool)], tag: bool, v: &[PathBuf]) {
        // Geri alma yalnız bu işlemin eklediğini çıkarır, çıkardığını ekler; başka pencerenin değişikliği durur.
        let old: Vec<Step> = names
            .iter()
            .map(|(n, add)| {
                let k = (tag, n.clone());
                let put = match self.book.shelf.m.get(&k) {
                    None => Put::Set(None),
                    Some(l) => {
                        let have: HashSet<&PathBuf> = l.iter().collect();
                        let hit = v.iter().filter(|p| have.contains(p) != *add).cloned().collect();
                        if *add { Put::Cut(hit) } else { Put::Add(hit) }
                    }
                };
                Step::Shelf(k, put)
            })
            .collect();
        let r = self.book.shelf.edit(|m| {
            for (n, add) in names {
                put(m, &(tag, n.clone()), &if *add { Put::Add(v.to_vec()) } else { Put::Cut(v.to_vec()) });
            }
        });
        if let Err(e) = r {
            return self.shelf_failed(e);
        }
        self.keep_undo(if tag { tr("Etiketler", "Tags") } else { tr("Albüm", "Album") }, old);
        self.home.dirty = true;
        let n = v.len();
        self.say(match (tag, names) {
            (false, [(a, true)]) => trf!("{n} dosya “{a}” albümüne eklendi", "{n} files added to “{a}”"),
            (false, [(a, false)]) => trf!("{n} dosya “{a}” albümünden çıkarıldı", "{n} files removed from “{a}”"),
            _ => trf!("{n} dosyanın etiketleri değişti", "Tags changed on {n} files"),
        });
        self.offer_undo();
        self.shelf_again();
    }
    /// Açık albüm ya da etiketin içeriği değiştiyse listeyi günceller.
    pub fn shelf_again(&mut self) {
        let Some(k) = self.shelf_key().filter(|_| self.screen == Screen::Browse) else { return };
        let Some(now) = self.book.shelf.m.get(&k).cloned() else {
            // Etiketin son dosyası da çıktı.
            self.go_home();
            return self.act(Act::HomeTab(2));
        };
        let have: HashSet<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
        let want: HashSet<&PathBuf> = now.iter().collect();
        let gone: HashSet<PathBuf> = have.iter().filter(|p| !want.contains(p)).cloned().collect();
        let new: Vec<PathBuf> = now.iter().filter(|p| !have.contains(*p)).cloned().collect();
        let new = self.found(&new);
        self.items.extend(new);
        if !gone.is_empty() {
            self.items.retain(|i| !gone.contains(&i.path));
            self.home.sels.retain(|p| !gone.contains(p));
            self.idx = self.idx.min(self.items.len().saturating_sub(1));
            self.home.sel = self.idx;
        }
        self.home.dirty = true;
    }
    fn ask_name_of(&mut self, a: Ask, t: String) {
        self.ask_for = a;
        let n = t.chars().count();
        self.url = Some(Field { text: t, caret: n, all: n > 0 && a != Ask::Tags });
    }
    /// Metin penceresinin yanıtı; `false` ise pencere açık kalır.
    pub fn al_text(&mut self, a: Ask, s: &str) -> bool {
        let clean = |s: &str| s.replace(['\t', '\n', '\r', '"'], " ").trim().to_string();
        let n = clean(s);
        if n.is_empty() && a != Ask::Tags {
            self.oops(tr("Bir ad yazın", "Type a name"));
            return false;
        }
        match a {
            Ask::Album => {
                let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
                let old = self.book.shelf.m.contains_key(&(false, n.clone()));
                if !v.is_empty() {
                    self.shelve(&[(n, true)], false, &v);
                } else if old {
                    self.oops(trf!("“{n}” adında bir albüm zaten var", "There's already an album named “{n}”"));
                    return false;
                } else {
                    match self.book.shelf.edit(|m| put(m, &(false, n.clone()), &Put::Add(vec![]))) {
                        Ok(()) => {
                            self.build_rows();
                            self.say(trf!("“{n}” oluşturuldu. Fotoğraf seçip sağ tıkla “Albüme ekle”yi kullanın.", "“{n}” created. Select photos, right-click and use “Add to album”."));
                        }
                        Err(e) => self.shelf_failed(e),
                    }
                }
            }
            Ask::Tags => {
                let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
                let mut new: Vec<String> = vec![];
                for t in s.split([',', ';']).map(clean).filter(|t| !t.is_empty()) {
                    // Aynı etiketin farklı büyüklükte yazılışı yeni etiket açmaz.
                    let t = self.book.shelf.names(true).find(|o| fold(o) == fold(&t)).cloned().unwrap_or(t);
                    if !new.contains(&t) {
                        new.push(t);
                    }
                }
                let old = self.common_tags(&v);
                let mut ch: Vec<(String, bool)> = new.iter().filter(|t| !old.contains(t)).map(|t| (t.clone(), true)).collect();
                ch.extend(old.iter().filter(|t| !new.contains(t)).map(|t| (t.clone(), false)));
                if !ch.is_empty() {
                    self.shelve(&ch, true, &v);
                }
            }
            _ => {
                let Some(k) = self.shelf_key().filter(|k| k.1 != n) else { return true };
                let to = (k.0, n.clone());
                if self.book.shelf.m.contains_key(&to) {
                    self.oops(trf!("“{n}” adı zaten kullanılıyor", "The name “{n}” is already in use"));
                    return false;
                }
                let was = self.book.shelf.m.get(&k).cloned();
                if let Err(e) = self.book.shelf.edit(|m| {
                    if let Some(v) = m.remove(&k) {
                        m.insert(to.clone(), v);
                    }
                }) {
                    self.shelf_failed(e);
                    return true;
                }
                self.keep_undo(tr("Yeniden adlandırma", "Rename"), vec![Step::Shelf(k.clone(), Put::Set(was)), Step::Shelf(to, Put::Set(None))]);
                self.source = if k.0 { Source::Tag(n) } else { Source::Album(n) };
            }
        }
        true
    }
    /// Geri alma: albüm ya da etiketi eski içeriğine döndürür.
    pub fn unshelve(&mut self, v: &[(Key, Put)]) -> io::Result<()> {
        self.book.shelf.edit(|m| v.iter().for_each(|(k, p)| put(m, k, p)))?;
        // Ad değişikliği geri alındıysa açık listenin adı da döner.
        if let Some(k) = self.shelf_key().filter(|k| !self.book.shelf.m.contains_key(k)) {
            if let Some((o, _)) = v.iter().find(|(o, w)| matches!(w, Put::Set(Some(_))) && o.0 == k.0) {
                self.source = if o.0 { Source::Tag(o.1.clone()) } else { Source::Album(o.1.clone()) };
            }
        }
        self.shelf_again();
        if self.screen == Screen::Home {
            self.build_rows();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(y: i64, m: i64, d: i64) -> i64 {
        days(y, m, d) * DAY
    }
    #[test]
    fn calendar() {
        for d in [-719_162, -1, 0, 59, 60, 11_016, 19_782, 20_810, 2_932_896] {
            let (y, m, n) = civil(d);
            assert_eq!(days(y, m, n), d);
        }
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(exif_time("2024:02:29 14:03:22"), Some(at(2024, 2, 29) + 14 * 3600 + 202));
        for bad in ["0000:00:00 00:00:00", "    :  :     :  :  ", "2023:02:29 10:00:00", "", "2024"] {
            assert_eq!(exif_time(bad), None, "{bad}");
        }
        assert_eq!(day_name(at(2026, 12, 21) + 5, at(2026, 12, 23)), "21 Aralık 2026 Pazartesi");
        assert_eq!(day_name(at(2026, 12, 22), at(2026, 12, 23) + 99), "Dün, 22 Aralık");
        assert_eq!(month_name(at(2025, 1, 31)), "Ocak 2025");
    }
    #[test]
    fn queries() {
        assert_eq!(parse("Doğum günü"), [Term::Text("dogum".into()), Term::Text("gunu".into())]);
        assert_eq!(parse("kamera:\"Canon EOS R5\" puan:4"), [Term::Cam("canon eos r5".into()), Term::Stars(4)]);
        assert_eq!(parse("tarih:2024"), [Term::Date(at(2024, 1, 1), at(2025, 1, 1))]);
        assert_eq!(parse("date:2024-12"), parse("tarih:12.2024"));
        assert_eq!(parse("tarih:29.02.2024"), [Term::Date(at(2024, 2, 29), at(2024, 3, 1))]);
        assert_eq!(parse("tarih:2022..2023"), [Term::Date(at(2022, 1, 1), at(2024, 1, 1))]);
        // Anlaşılmayan süzgeç düz yazı sayılır, arama her şeyi göstermez.
        assert_eq!(parse("tarih:yarın 12:30 \"açık"), [Term::Text("tarih:yarin".into()), Term::Text("12:30".into()), Term::Text("acik".into())]);
        let (tags, albums) = (vec![fold("Aile")], vec![fold("Yaz Tatili")]);
        let f = Facts { name: "IMG_1.CR2", ext: "cr2", kind: Kind::Raw, at: at(2024, 6, 1) + 9, cam: "Canon EOS R5", stars: 3, tags: &tags, albums: &albums };
        for q in ["", "img", "canon", "aile", "tatil", "tür:raw", "tur:cr2 puan:3", "tür:foto tarih:2024-06", "etiket:aile albüm:yaz kamera:eos"] {
            assert!(hits(&parse(q), &f), "{q}");
        }
        for q in ["img canon2", "tür:video", "puan:4", "tarih:2023", "tarih:2024-07", "etiket:yaz", "kamera:nikon"] {
            assert!(!hits(&parse(q), &f), "{q}");
        }
    }
    #[test]
    fn shelf_survives_moves_other_windows_and_unreadable_files() {
        let d = std::env::temp_dir().join(format!("better-raf-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("etiketler.tsv"), "gelecek\tx\ty\n").unwrap();
        let (mut a, mut b) = (Shelf::load(&d), Shelf::load(&d));
        let p = |s: &str| PathBuf::from(s);
        a.edit(|m| drop(m.insert((false, "Tatil".into()), vec![p("C:\\1.jpg"), p("C:\\2.jpg")]))).unwrap();
        b.edit(|m| drop(m.insert((true, "aile".into()), vec![p("C:\\1.jpg")]))).unwrap();
        b.edit(|m| drop(m.insert((false, "Boş".into()), vec![]))).unwrap();
        b.moved(&[(p("C:\\1.jpg"), p("D:\\yeni.jpg"))]).unwrap();
        let c = Shelf::load(&d);
        assert_eq!(c.m[&(false, "Tatil".into())], [p("D:\\yeni.jpg"), p("C:\\2.jpg")]);
        assert_eq!(c.of(true, &p("D:\\yeni.jpg")), ["aile"]);
        assert_eq!(c.names(false).collect::<Vec<_>>(), ["Boş", "Tatil"]);
        assert!(std::fs::read_to_string(d.join("etiketler.tsv")).unwrap().contains("gelecek\tx\ty"));
        let was = std::fs::read(d.join("etiketler.tsv")).unwrap();
        crate::guvenli::unreadable(&d.join("etiketler.tsv"), || assert!(b.edit(|m| m.clear()).is_err()));
        assert!(std::fs::read(d.join("etiketler.tsv")).unwrap() == was);
        // Açılışta okunamadıysa taşınan dosya "hiçbir albümde yok" sayılmaz; kayıt açılınca yeni yeri işlenir.
        let mut e = None;
        crate::guvenli::unreadable(&d.join("etiketler.tsv"), || e = Some(Shelf::load(&d)));
        let mut e = e.unwrap();
        assert!(e.m.is_empty() && e.blind);
        e.moved(&[(p("C:\\2.jpg"), p("D:\\2.jpg"))]).unwrap();
        assert_eq!(Shelf::load(&d).m[&(false, "Tatil".into())][1], p("D:\\2.jpg"));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn index_reads_dates_caches_and_stops() {
        let d = std::env::temp_dir().join(format!("better-cekim-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let mut e = b"\xFF\xD8\xFF\xE1".to_vec();
        let mut x = b"Exif\0\0II*\0\x08\0\0\0\x02\0".to_vec();
        x.extend([0x10, 1, 2, 0, 5, 0, 0, 0, 38, 0, 0, 0, 0x69, 0x87, 4, 0, 1, 0, 0, 0, 44, 0, 0, 0, 0, 0, 0, 0]);
        x.extend(b"Test\0\0\x01\0\x03\x90\x02\0\x14\0\0\0\x3E\0\0\0\0\0\0\0");
        x.extend(b"2021:07:15 08:09:10\0");
        e.extend(((x.len() + 2) as u16).to_be_bytes());
        e.extend(x);
        e.extend(b"\xFF\xD9");
        let mut want: Vec<Want> = vec![];
        for i in 0..600 {
            let p = d.join(format!("{i}.jpg"));
            std::fs::write(&p, &e).unwrap();
            want.push((p, e.len() as u64, 7, Kind::Jpeg));
        }
        let run = |stop: &AtomicBool, w: &[Want], halt: usize| {
            let got = std::sync::Mutex::new((Shots::new(), 0));
            index(w.to_vec(), &d.join("c.tsv"), stop, &|s, n, all| {
                let mut g = got.lock().unwrap();
                g.0.extend(s);
                g.1 = all;
                if n >= halt {
                    stop.store(true, SeqCst);
                }
            });
            got.into_inner().unwrap()
        };
        // Durdurulunca okunanlar saklanır, kalanı sonraki taramada okunur.
        let a = run(&AtomicBool::new(false), &want, 1);
        assert_eq!((a.0.len(), a.1), (256, 600));
        let b = run(&AtomicBool::new(false), &want, usize::MAX);
        assert_eq!((b.0.len(), b.1), (600, 344));
        let s = &b.0[&want[0].0];
        assert_eq!((s.at, &*s.cam), (at(2021, 7, 15) + 8 * 3600 + 550, "Test"));
        // Değişen dosya yeniden okunur.
        want[3].2 = 8;
        assert_eq!(run(&AtomicBool::new(false), &want, usize::MAX).1, 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
