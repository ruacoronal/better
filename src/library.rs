//! Medya merkezi kitaplığı: klasör taraması, izleme geçmişi, kayıtlı listeler.
use crate::formats::{kind_of, Kind};
use crate::items::{is_hidden, is_url, natural, Item};
use crate::util::file_name;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub struct Library {
    pub videos: Vec<Item>,
    pub photos: Vec<Item>,
    pub music: Vec<Item>,
    pub lists: Vec<Item>,
    pub docs: Vec<Item>,
    /// Sınıra ulaşıldı: kitaplıkta daha çok dosya var.
    pub full: bool,
    pub stopped: bool,
}
pub const LIMIT: usize = 40_000;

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
pub fn scan(dirs: &[PathBuf], stop: &std::sync::atomic::AtomicBool) -> Library {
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
            if n >= LIMIT || stop.load(std::sync::atomic::Ordering::Relaxed) {
                l.full = n >= LIMIT;
                l.stopped = !l.full;
                break;
            }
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
                Kind::Pdf | Kind::Comic => &mut l.docs,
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
        if l.full || l.stopped {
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
type Seen = BTreeMap<String, (f64, f64, u64, String)>;
impl Store {
    pub fn load(dir: &Path) -> Store {
        let mut s = Store { dir: dir.into(), seen: BTreeMap::new(), lists: vec![], dirs: vec![] };
        s.seen = s.read_seen().unwrap_or_default();
        s.lists = s.read_lists().unwrap_or_default();
        s.dirs = s.read_dirs().unwrap_or_default();
        s
    }
    fn rd(&self, n: &str) -> io::Result<String> {
        crate::guvenli::read_text(&self.dir.join(n))
    }
    fn read_seen(&self) -> io::Result<Seen> {
        let mut m = BTreeMap::new();
        for l in self.rd("gecmis.tsv")?.lines() {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() >= 5 {
                m.insert(c[0].into(), (c[1].parse().unwrap_or(0.0), c[2].parse().unwrap_or(0.0), c[3].parse().unwrap_or(0), c[4].into()));
            }
        }
        Ok(m)
    }
    fn read_lists(&self) -> io::Result<Vec<(String, String)>> {
        Ok(self.rd("listeler.tsv")?.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect())
    }
    fn read_dirs(&self) -> io::Result<Vec<PathBuf>> {
        Ok(self.rd("klasorler.txt")?.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect())
    }
    fn wr(&self, n: &str, t: String) -> io::Result<()> {
        let _ = std::fs::create_dir_all(&self.dir);
        crate::util::write_atomic(&self.dir.join(n), t.as_bytes())
    }
    /// Doğru olan diskteki hâldir: değişiklik onun güncel sürümüne uygulanır, başka pencerenin yazdığı kaybolmaz.
    /// Dosya okunamıyorsa kayıttan vazgeçilir: boş sayıp yazmak bütün geçmişi silerdi.
    fn edit_seen(&mut self, f: impl FnOnce(&mut Seen)) -> io::Result<()> {
        crate::guvenli::locked("gecmis", || {
            let mut m = self.read_seen()?;
            f(&mut m);
            // En yeni 300 kayıt tutulur.
            let mut v: Vec<_> = m.iter().map(|(k, v)| (v.2, k.clone())).collect();
            v.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, k) in v.into_iter().skip(300) {
                m.remove(&k);
            }
            self.wr("gecmis.tsv", m.iter().map(|(k, v)| format!("{k}\t{:.1}\t{:.1}\t{}\t{}\n", v.0, v.1, v.2, v.3.replace(['\t', '\n'], " "))).collect())?;
            self.seen = m;
            Ok(())
        })
    }
    pub fn forget(&mut self, key: &str) -> io::Result<()> {
        self.edit_seen(|m| {
            m.remove(key);
        })
    }
    pub fn clear_seen(&mut self) -> io::Result<()> {
        self.edit_seen(|m| m.clear())
    }
    pub fn mark(&mut self, key: &str, title: &str, pos: f64, dur: f64) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = self.edit_seen(|m| {
            m.insert(key.replace(['\t', '\n'], " "), (pos, dur, now, title.into()));
        });
    }
    /// Dosya taşınınca ya da adı değişince kaldığı yer de taşınır.
    pub fn moved(&mut self, from: &str, to: &str) {
        if self.seen.contains_key(from) {
            let _ = self.edit_seen(|m| {
                if let Some(v) = m.remove(from) {
                    m.insert(to.into(), v);
                }
            });
        }
    }
    /// Kaldığı yer; başta ya da sondaysa baştan başlanır.
    pub fn resume(&self, key: &str) -> Option<f64> {
        self.seen.get(key).filter(|v| v.1 > 120.0 && v.0 > 20.0 && v.0 < v.1 * 0.95).map(|v| v.0)
    }
    /// Yarım kalanlar, en son izlenen önce.
    pub fn continuing(&self) -> Vec<Item> {
        let mut v: Vec<_> = self.seen.iter().filter(|(k, _)| self.resume(k).is_some() && (is_url(k) || Path::new(k).exists())).collect();
        v.sort_by(|a, b| b.1 .2.cmp(&a.1 .2));
        v.into_iter().take(20).map(|(k, s)| Item { title: s.3.clone(), ..if is_url(k) { Item::from_url(k) } else { Item::known(Path::new(k)) } }).collect()
    }
    /// Son açılan yayınlar (süresi olmayan ağ adresleri).
    pub fn recent_streams(&self) -> Vec<Item> {
        let mut v: Vec<_> = self.seen.iter().filter(|(k, s)| is_url(k) && s.1 <= 120.0).collect();
        v.sort_by(|a, b| b.1 .2.cmp(&a.1 .2));
        v.into_iter().take(20).map(|(k, s)| Item { title: s.3.clone(), ..Item::from_url(k) }).collect()
    }
    fn edit_lists(&mut self, f: impl FnOnce(&mut Vec<(String, String)>)) -> io::Result<()> {
        crate::guvenli::locked("listeler", || {
            let mut v = self.read_lists()?;
            f(&mut v);
            self.wr("listeler.tsv", v.iter().map(|l| format!("{}\t{}\n", l.0, l.1)).collect())?;
            self.lists = v;
            Ok(())
        })
    }
    pub fn add_list(&mut self, name: &str, src: &str) -> io::Result<()> {
        self.edit_lists(|v| {
            v.retain(|l| l.1 != src);
            v.insert(0, (name.replace(['\t', '\n'], " "), src.into()));
        })
    }
    pub fn remove_list(&mut self, src: &str) -> io::Result<()> {
        self.edit_lists(|v| v.retain(|l| l.1 != src))
    }
    fn edit_dirs(&mut self, f: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
        crate::guvenli::locked("klasorler", || {
            let mut v = self.read_dirs()?;
            f(&mut v);
            self.wr("klasorler.txt", v.iter().map(|d| format!("{}\n", d.display())).collect())?;
            self.dirs = v;
            Ok(())
        })
    }
    pub fn add_dir(&mut self, d: &Path) -> io::Result<()> {
        self.edit_dirs(|v| {
            if !v.iter().any(|x| x == d) {
                v.push(d.into());
            }
        })
    }
    pub fn remove_dir(&mut self, d: &Path) -> io::Result<()> {
        self.edit_dirs(|v| v.retain(|x| x != d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_windows_share_history() {
        let d = std::env::temp_dir().join(format!("better-gecmis-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (mut a, mut b) = (Store::load(&d), Store::load(&d));
        a.mark("C:\\bir.mkv", "Bir", 50.0, 900.0);
        b.mark("C:\\iki.mkv", "İki", 70.0, 900.0);
        a.add_list("L1", "http://a").unwrap();
        b.add_list("L2", "http://b").unwrap();
        a.add_dir(Path::new("C:\\x")).unwrap();
        b.add_dir(Path::new("C:\\y")).unwrap();
        a.moved("C:\\bir.mkv", "C:\\yeni.mkv");
        b.remove_list("http://a").unwrap();
        a.remove_dir(Path::new("C:\\y")).unwrap();
        let c = Store::load(&d);
        assert_eq!(c.seen.keys().map(|s| s.as_str()).collect::<Vec<_>>(), ["C:\\iki.mkv", "C:\\yeni.mkv"]);
        assert_eq!((c.lists.len(), c.lists[0].1.as_str(), c.dirs), (1, "http://b", vec![PathBuf::from("C:\\x")]));
        // Bir pencerede temizlenen geçmiş ötekinin belleğinden geri gelmez.
        // Okunamayan geçmiş ve listeler boş sayılıp ezilmez.
        for f in ["gecmis.tsv", "listeler.tsv", "klasorler.txt"] {
            crate::guvenli::unreadable(&d.join(f), || {
                a.mark("C:\\dort.mkv", "Dört", 30.0, 900.0);
                let _ = (a.add_list("L4", "http://d"), a.add_dir(Path::new("C:\\z")));
            });
            a.forget("C:\\dort.mkv").unwrap();
            let _ = (a.remove_list("http://d"), a.remove_dir(Path::new("C:\\z")));
        }
        let c = Store::load(&d);
        assert_eq!((c.seen.len(), c.lists.len(), c.dirs.len()), (2, 1, 1));
        a.clear_seen().unwrap();
        b.mark("C:\\uc.mkv", "Üç", 30.0, 900.0);
        assert_eq!(Store::load(&d).seen.len(), 1);
        for f in ["gecmis.tsv", "listeler.tsv", "klasorler.txt"] {
            std::fs::remove_file(d.join(f)).unwrap();
        }
        std::fs::remove_dir(d).unwrap();
    }
}
