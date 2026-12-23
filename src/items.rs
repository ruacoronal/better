//! Gezilebilir öğeler: yerel dosyalar ve ağ yayınları aynı türle temsil edilir.
use crate::formats::{kind_at, kind_of, kind_open, worth_probing, Kind};
use crate::util::{ext_of, file_name, pcw, wpath};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::Win32::UI::Shell::StrCmpLogicalW;

#[derive(Clone, Debug)]
pub struct Item {
    /// Yerel yol ya da adres.
    pub path: PathBuf,
    pub url: bool,
    pub title: String,
    pub kind: Kind,
    pub size: u64,
    pub time: SystemTime,
    pub logo: String,
    pub group: String,
    /// Yayına özel mpv seçenekleri (user-agent, referrer…).
    pub opts: Vec<(String, String)>,
}
impl Item {
    pub fn file(p: &Path) -> Item {
        Item { kind: kind_open(p), ..Item::bare(p) }
    }
    fn bare(p: &Path) -> Item {
        let m = std::fs::metadata(p).ok();
        Item {
            path: p.into(),
            url: false,
            title: file_name(p),
            kind: Kind::Unknown,
            size: m.as_ref().map_or(0, |m| m.len()),
            time: m.and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH),
            logo: String::new(),
            group: String::new(),
            opts: vec![],
        }
    }
    /// Daha önce açılmış dosya: uzantısı tanınıyorsa içine bakılmaz.
    pub fn known(p: &Path) -> Item {
        Item { kind: kind_at(p), ..Item::bare(p) }
    }
    pub fn from_url(u: &str) -> Item {
        let clean = u.split(['?', '#', '|']).next().unwrap_or(u);
        let k = kind_of(Path::new(clean));
        let host = u.split("://").nth(1).and_then(|s| s.split(['/', '?']).next()).unwrap_or(u);
        // Parola içeren adreslerde kullanıcı bilgisi başlıkta gösterilmez.
        let host = host.rsplit('@').next().unwrap_or(host);
        let last = clean.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        Item {
            path: u.into(),
            url: true,
            title: if last.is_empty() || last == host { host.to_string() } else { last.to_string() },
            kind: if k.is_media() { k } else { Kind::Video },
            size: 0,
            time: SystemTime::UNIX_EPOCH,
            logo: String::new(),
            group: String::new(),
            opts: vec![],
        }
    }
    pub fn key(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}
pub fn is_url(s: &str) -> bool {
    let s = s.trim();
    s.split_once("://").is_some_and(|(p, r)| matches!(p.to_ascii_lowercase().as_str(), "http" | "https" | "rtsp" | "rtsps" | "rtmp" | "rtmps" | "udp" | "rtp" | "mms" | "mmsh" | "srt" | "ftp") && !r.is_empty())
}
/// Dosya Gezgini ile aynı sıra: "foto2" < "foto10".
pub fn natural(a: &Path, b: &Path) -> Ordering {
    unsafe { StrCmpLogicalW(pcw(&wpath(a)), pcw(&wpath(b))) }.cmp(&0)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sort {
    Name,
    Date,
    Size,
}
pub fn sort(v: &mut [Item], by: Sort) {
    match by {
        Sort::Name => v.sort_by(|a, b| natural(&a.path, &b.path)),
        Sort::Date => v.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| natural(&a.path, &b.path))),
        Sort::Size => v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| natural(&a.path, &b.path))),
    }
}
/// Klasördeki tüm desteklenen dosyalar. Boyut ve tarih dizin kaydından gelir; yalnızca uzantısı
/// tanınmayanların ilk baytlarına bakılır, o da kısa bir süreyle sınırlıdır.
pub fn list_dir(dir: &Path, by: Sort) -> Vec<Item> {
    use std::os::windows::fs::MetadataExt;
    let mut v = vec![];
    let mut spent = std::time::Duration::ZERO;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let mut kind = kind_of(&p);
            if kind == Kind::Playlist || kind == Kind::Unknown && (spent.as_millis() > 150 || !worth_probing(&ext_of(&p))) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() || is_hidden(&m) {
                continue;
            }
            if kind == Kind::Unknown {
                // Yalnızca bulutta duran dosyaya bakmak onu indirtir.
                const CLOUD: u32 = 0x40_0000 | 0x4_0000 | 0x1000;
                if m.len() < 16 || m.file_attributes() & CLOUD != 0 {
                    continue;
                }
                let t = std::time::Instant::now();
                kind = kind_at(&p);
                spent += t.elapsed();
                if matches!(kind, Kind::Unknown | Kind::Playlist) {
                    continue;
                }
            }
            v.push(Item {
                title: file_name(&p),
                path: p,
                url: false,
                kind,
                size: m.len(),
                time: m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                logo: String::new(),
                group: String::new(),
                opts: vec![],
            });
        }
    }
    sort(&mut v, by);
    v
}
pub fn is_hidden(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x6 != 0
}
