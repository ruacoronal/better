//! Medya merkezi kitaplığı: klasör taraması, izleme geçmişi, kayıtlı listeler.
use crate::formats::{kind_of, Kind};
use crate::items::{is_hidden, is_url, natural, Item};
use crate::util::file_name;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub struct Library {
    pub videos: Vec<Item>,
    pub photos: Vec<Item>,
    pub music: Vec<Item>,
    pub lists: Vec<Item>,
    pub docs: Vec<Item>,
}
const LIMIT: usize = 40_000;

/// Her zaman taranan klasörler. Sınamalarda kişisel klasörler yerine örnek klasör verilebilir.
pub fn roots() -> Vec<PathBuf> {
    static R: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    R.get_or_init(|| std::env::var_os("BETTER_KITAPLIK").map(|p| vec![PathBuf::from(p)]).unwrap_or_else(default_dirs)).clone()
}
pub fn default_dirs() -> Vec<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::*;
    let mut v = vec![];
    for id in [&FOLDERID_Videos, &FOLDERID_Pictures, &FOLDERID_Music] {
        unsafe {
            if let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) {
                v.push(PathBuf::from(p.to_string().unwrap_or_default()));
                CoTaskMemFree(Some(p.0 as *const _));
            }
        }
    }
    v
}
pub fn scan(dirs: &[PathBuf]) -> Library {
    let mut l = Library::default();
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<(PathBuf, u32)> = dirs.iter().map(|d| (d.clone(), 0)).collect();
    let mut n = 0;
    while let Some((d, depth)) = stack.pop() {
        if !seen.insert(d.to_string_lossy().to_lowercase()) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if is_hidden(&m) {
                continue;
            }
            let p = e.path();
            if m.is_dir() {
                if depth < 6 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            // Simgesel bağlantılar döngü oluşturabilir, izlenmez.
            if !m.is_file() {
                continue;
            }
            let kind = kind_of(&p);
            let to = match kind {
                Kind::Video => &mut l.videos,
                Kind::Audio => &mut l.music,
                Kind::Playlist => &mut l.lists,
                Kind::Pdf => &mut l.docs,
                Kind::Unknown => continue,
                _ => &mut l.photos,
            };
            to.push(Item {
                title: if kind.is_image() { file_name(&p) } else { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() },
                group: p.parent().map(file_name).unwrap_or_default(),
                path: p,
                url: false,
                kind,
                size: m.len(),
                time: m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                logo: String::new(),
                opts: vec![],
            });
            n += 1;
        }
        if n > LIMIT {
            break;
        }
    }
    for v in [&mut l.videos, &mut l.photos, &mut l.music, &mut l.lists, &mut l.docs] {
        v.sort_by(|a, b| b.time.cmp(&a.time));
    }
    l
}
/// Klasöre göre gruplar; en yeni içerikli klasör önce gelir, içi doğal sırada.
pub fn by_folder(v: &[Item]) -> Vec<(String, Vec<Item>)> {
    let mut order: Vec<PathBuf> = vec![];
    let mut m: HashMap<PathBuf, Vec<Item>> = HashMap::new();
    for i in v {
        let d = i.path.parent().unwrap_or(Path::new("")).to_path_buf();
        if !m.contains_key(&d) {
            order.push(d.clone());
        }
        m.entry(d).or_default().push(i.clone());
    }
    order
        .into_iter()
        .map(|d| {
            let mut x = m.remove(&d).unwrap();
            if !x[0].kind.is_image() {
                x.sort_by(|a, b| natural(&a.path, &b.path));
            }
            (file_name(&d), x)
        })
        .collect()
}

/// İzleme geçmişi ve kullanıcının eklediği listeler/klasörler.
pub struct Store {
    dir: PathBuf,
    /// yol → (konum, süre, zaman, başlık)
    pub seen: BTreeMap<String, (f64, f64, u64, String)>,
    pub lists: Vec<(String, String)>,
    pub dirs: Vec<PathBuf>,
}
impl Store {
    pub fn load(dir: &Path) -> Store {
        let rd = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
        let mut s = Store { dir: dir.into(), seen: BTreeMap::new(), lists: vec![], dirs: vec![] };
        for l in rd("gecmis.tsv").lines() {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() >= 5 {
                s.seen.insert(c[0].into(), (c[1].parse().unwrap_or(0.0), c[2].parse().unwrap_or(0.0), c[3].parse().unwrap_or(0), c[4].into()));
            }
        }
        for l in rd("listeler.tsv").lines() {
            if let Some((a, b)) = l.split_once('\t') {
                s.lists.push((a.into(), b.into()));
            }
        }
        s.dirs = rd("klasorler.txt").lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect();
        s
    }
    fn wr(&self, n: &str, t: String) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.dir.join(n), t);
    }
    pub fn save_seen(&mut self) {
        // En yeni 300 kayıt tutulur.
        let mut v: Vec<_> = self.seen.iter().map(|(k, v)| (v.2, k.clone())).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, k) in v.into_iter().skip(300) {
            self.seen.remove(&k);
        }
        let t = self.seen.iter().map(|(k, v)| format!("{k}\t{:.1}\t{:.1}\t{}\t{}\n", v.0, v.1, v.2, v.3.replace(['\t', '\n'], " "))).collect();
        self.wr("gecmis.tsv", t);
    }
    pub fn mark(&mut self, key: &str, title: &str, pos: f64, dur: f64) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        self.seen.insert(key.replace(['\t', '\n'], " "), (pos, dur, now, title.into()));
        self.save_seen();
    }
    /// Kaldığı yer; başta ya da sondaysa baştan başlanır.
    pub fn resume(&self, key: &str) -> Option<f64> {
        self.seen.get(key).filter(|v| v.1 > 120.0 && v.0 > 20.0 && v.0 < v.1 * 0.95).map(|v| v.0)
    }
    /// Yarım kalanlar, en son izlenen önce.
    pub fn continuing(&self) -> Vec<Item> {
        let mut v: Vec<_> = self.seen.iter().filter(|(k, _)| self.resume(k).is_some() && (is_url(k) || Path::new(k).exists())).collect();
        v.sort_by(|a, b| b.1 .2.cmp(&a.1 .2));
        v.into_iter().take(20).map(|(k, s)| Item { title: s.3.clone(), ..if is_url(k) { Item::from_url(k) } else { Item::file(Path::new(k)) } }).collect()
    }
    /// Son açılan yayınlar (süresi olmayan ağ adresleri).
    pub fn recent_streams(&self) -> Vec<Item> {
        let mut v: Vec<_> = self.seen.iter().filter(|(k, s)| is_url(k) && s.1 <= 120.0).collect();
        v.sort_by(|a, b| b.1 .2.cmp(&a.1 .2));
        v.into_iter().take(20).map(|(k, s)| Item { title: s.3.clone(), ..Item::from_url(k) }).collect()
    }
    pub fn add_list(&mut self, name: &str, src: &str) {
        self.lists.retain(|l| l.1 != src);
        self.lists.insert(0, (name.replace(['\t', '\n'], " "), src.into()));
        self.wr("listeler.tsv", self.lists.iter().map(|l| format!("{}\t{}\n", l.0, l.1)).collect());
    }
    pub fn remove_list(&mut self, src: &str) {
        self.lists.retain(|l| l.1 != src);
        self.wr("listeler.tsv", self.lists.iter().map(|l| format!("{}\t{}\n", l.0, l.1)).collect());
    }
    pub fn add_dir(&mut self, d: &Path) {
        if !self.dirs.iter().any(|x| x == d) {
            self.dirs.push(d.into());
        }
        self.save_dirs();
    }
    pub fn save_dirs(&self) {
        self.wr("klasorler.txt", self.dirs.iter().map(|d| format!("{}\n", d.display())).collect());
    }
}
