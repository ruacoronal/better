//! Güncelleme: GitHub'daki son sürümü sorar, kurulum dosyasını indirip özetini doğrular ve çalıştırır.
//! Kullanıcı istemeden hiçbir bağlantı kurulmaz; günlük denetim Ayarlar'dan açılır.
use crate::dil::tr;
use crate::trf;
use crate::app::*;
use crate::loader::{Msg, Tx};
use crate::ui::{b, bo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const LATEST: &str = "https://api.github.com/repos/ruacoronal/better/releases/latest";
const FILES: &str = "https://github.com/ruacoronal/better/releases/download/";
pub const PAGE: &str = "https://github.com/ruacoronal/better/releases/latest";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIMIT: u64 = 300 << 20;
type Ver = (u32, u32, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub ver: Ver,
    url: String,
    size: u64,
    sha: String,
}
impl Release {
    pub fn name(&self) -> String {
        format!("{}.{}.{}", self.ver.0, self.ver.1, self.ver.2)
    }
    fn file(&self) -> PathBuf {
        folder().join(format!("Better-Kurulum-{}.exe", self.name()))
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    New(Release),
    Loading(Release, f32),
    Ready(Release),
    Fail(String),
}
#[derive(Default)]
pub struct Updater {
    pub state: State,
    stop: Arc<AtomicBool>,
    launched: Option<std::time::Instant>,
}

/// Sınamalar yerel bir sunucuya yönlendirebilir; dağıtılan programda adres sabittir.
fn sources() -> (String, String) {
    #[cfg(feature = "arac")]
    if let Ok(u) = std::env::var("BETTER_GUNCEL") {
        return (format!("{u}latest"), u);
    }
    (LATEST.into(), FILES.into())
}
fn folder() -> PathBuf {
    std::env::temp_dir().join("Better-guncelleme")
}
fn version(s: &str) -> Option<Ver> {
    let mut p = s.trim().trim_start_matches('v').split('.').map(|n| n.parse::<u32>().ok());
    let v = (p.next()??, p.next()??, p.next()??);
    p.next().is_none().then_some(v)
}
pub fn sha256(d: &[u8]) -> String {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut o = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut o) };
    if r.is_err() {
        return String::new();
    }
    o.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- küçük JSON okuyucu

#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}
impl Json {
    fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { b: s.as_bytes(), i: 0 };
        let v = p.value(0)?;
        p.space();
        (p.i == p.b.len()).then_some(v)
    }
    fn at(&self, k: &str) -> &Json {
        match self {
            Json::Map(m) => m.iter().find(|x| x.0 == k).map_or(&Json::Null, |x| &x.1),
            _ => &Json::Null,
        }
    }
    fn str(&self) -> &str {
        if let Json::Str(s) = self { s } else { "" }
    }
    fn num(&self) -> f64 {
        if let Json::Num(n) = self { *n } else { 0.0 }
    }
    fn list(&self) -> &[Json] {
        if let Json::List(v) = self { v } else { &[] }
    }
}
struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}
impl Parser<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        self.space();
        (*self.b.get(self.i)? == c).then(|| self.i += 1)
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self, deep: u32) -> Option<Json> {
        if deep > 64 {
            return None;
        }
        self.space();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut m = vec![];
                if self.eat(b'}').is_some() {
                    return Some(Json::Map(m));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    self.eat(b':')?;
                    m.push((k, self.value(deep + 1)?));
                    if self.eat(b',').is_none() {
                        self.eat(b'}')?;
                        return Some(Json::Map(m));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                if self.eat(b']').is_some() {
                    return Some(Json::List(v));
                }
                loop {
                    v.push(self.value(deep + 1)?);
                    if self.eat(b',').is_none() {
                        self.eat(b']')?;
                        return Some(Json::List(v));
                    }
                }
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'n' => self.word("null", Json::Null),
            _ => {
                let from = self.i;
                while self.b.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[from..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }
    fn hex(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        if *self.b.get(self.i)? != b'"' {
            return None;
        }
        self.i += 1;
        let mut o = vec![];
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(o).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    let c = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let a = self.hex()?;
                            // Temel düzlem dışındaki harfler iki parça hâlinde gelir.
                            let n = if (0xD800..0xDC00).contains(&a) && self.b[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                let l = self.hex()?;
                                0x10000 + ((a - 0xD800) << 10) + l.wrapping_sub(0xDC00).min(0x3FF)
                            } else {
                                a
                            };
                            char::from_u32(n).unwrap_or('\u{fffd}')
                        }
                        c => c as char,
                    };
                    o.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                c => o.push(c),
            }
        }
    }
}

// ---------------------------------------------------------------- denetim ve indirme

/// Sürüm bilgisinden kurulum dosyasını seçer. Beklenmeyen bir adres ya da eksik özet kabul edilmez.
fn pick(json: &str, files: &str) -> Result<Release, String> {
    let bad = || tr("Sürüm bilgisi okunamadı. Daha sonra yeniden deneyin.", "The version info couldn't be read. Try again later.").to_string();
    let j = Json::parse(json).ok_or_else(bad)?;
    let ver = version(j.at("tag_name").str()).ok_or_else(bad)?;
    let mut r = Release { ver, url: String::new(), size: 0, sha: String::new() };
    let want = r.file().file_name().unwrap_or_default().to_string_lossy().into_owned();
    let a = j.at("assets").list().iter().find(|a| a.at("name").str() == want).ok_or(tr("Yeni sürümün kurulum dosyası henüz yüklenmemiş.", "The new version's installer hasn't been uploaded yet."))?;
    r.url = a.at("browser_download_url").str().into();
    r.size = a.at("size").num() as u64;
    r.sha = a.at("digest").str().strip_prefix("sha256:").unwrap_or_default().to_ascii_lowercase();
    let ok = r.url.starts_with(files) && r.sha.len() == 64 && (1..=LIMIT).contains(&r.size);
    if ok { Ok(r) } else { Err(bad()) }
}
fn check() -> Result<State, String> {
    let (api, files) = sources();
    let b = crate::net::get(&api, 4 << 20)?;
    let r = pick(&String::from_utf8_lossy(&b), &files)?;
    // Yalnızca daha yeni sürüm güncellemedir; geri gidilmez.
    Ok(if Some(r.ver) <= version(VERSION) {
        State::Current
    } else if intact(&r) {
        State::Ready(r)
    } else {
        State::New(r)
    })
}
/// Gerçek sunucuyu sınar: son sürüm, durum ve dosyanın başı eldeki kopyayla aynı mı?
#[cfg(feature = "arac")]
pub fn probe(local: &Path) -> Result<(String, State, bool, usize, bool), String> {
    let (api, files) = sources();
    let r = pick(&String::from_utf8_lossy(&crate::net::get(&api, 4 << 20)?), &files)?;
    let mine = std::fs::read(local).map_err(|e| e.to_string())?;
    let head = crate::net::head(&r.url, 1_500_000)?;
    Ok((r.name(), check()?, sha256(&mine) == r.sha, head.len(), mine.starts_with(&head)))
}
fn intact(r: &Release) -> bool {
    std::fs::read(r.file()).is_ok_and(|b| b.len() as u64 == r.size && sha256(&b) == r.sha)
}
fn download(r: &Release, stop: &AtomicBool, tx: &Tx) -> Result<State, String> {
    let shown = std::cell::Cell::new(0);
    let b = crate::net::fetch(&r.url, r.size as usize, "", "", &|n| {
        let p = n as u64 * 100 / r.size;
        if p != shown.replace(p) {
            tx.send(Msg::Update(State::Loading(r.clone(), p as f32 / 100.0), false));
        }
        !stop.load(Ordering::Relaxed)
    });
    if stop.load(Ordering::Relaxed) {
        return Ok(State::New(r.clone()));
    }
    let b = b?;
    if b.len() as u64 != r.size || sha256(&b) != r.sha {
        return Err(tr("İndirilen dosya doğrulanamadı, bu yüzden silindi. Yeniden deneyin.", "The downloaded file couldn't be verified, so it was deleted. Try again.").into());
    }
    let bad = |e: std::io::Error| trf!("İndirilen dosya kaydedilemedi: {e}", "The downloaded file couldn't be saved: {e}");
    std::fs::create_dir_all(folder()).map_err(bad)?;
    crate::util::write_atomic(&r.file(), &b).map_err(bad)?;
    Ok(State::Ready(r.clone()))
}
/// Kurulmuş sürümlerin indirme artıklarını siler.
fn clean() {
    for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        let v = n.strip_prefix("Better-Kurulum-").and_then(|n| n.strip_suffix(".exe")).and_then(version);
        if v.is_some() && v <= version(VERSION) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let _ = std::fs::remove_dir(folder()); // yalnızca boşsa silinir
}
fn now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs() as f64)
}
fn portable() -> bool {
    let root = std::env::var("BETTER_KAYIT").unwrap_or("Software".into());
    let me = std::env::current_exe().unwrap_or_default();
    let same = |d: PathBuf| me.parent().is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(d.as_os_str()));
    !crate::kur::installed(&root).is_some_and(same)
}
fn launch(f: &Path, open: Option<String>) -> Result<(), String> {
    use std::process::{Command, Stdio};
    // Kurulum bu pencereyi kapatıp dosyaları yeniler, sonra Better'ı yeniden açar (src/kur.rs).
    Command::new(f)
        .arg("--guncelle")
        .args(open.map(|p| format!("--ac={p}")))
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| trf!("Kurulum başlatılamadı: {e}", "The installer couldn't be started: {e}"))
}

impl App {
    /// Açılışta bir kez: artıkları temizler, günlük denetim açıksa ve vakti geldiyse sorar.
    pub fn update_startup(&mut self) {
        let due = self.st.num("oto_guncel", 0.0) > 0.0 && (now() - self.st.num("guncel_son", 0.0)).abs() > 86400.0;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4)); // açılışla yarışmasın
            clean();
            if due {
                // Kendiliğinden denetim sessizdir: bağlantı yoksa kullanıcı rahatsız edilmez.
                if let Ok(s) = check() {
                    tx.send(Msg::Update(s, true));
                }
            }
        });
    }
    fn update_task(&mut self, f: impl FnOnce(&Tx) -> Result<State, String> + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let s = f(&tx).unwrap_or_else(State::Fail);
            tx.send(Msg::Update(s, false));
        });
    }
    pub fn on_update(&mut self, s: State, auto: bool) {
        let checked = matches!(s, State::Current | State::New(_) | State::Ready(_));
        if checked {
            self.st.set("guncel_son", now());
        }
        if auto {
            // Kullanıcı bu arada kendisi başlattıysa onun işi geçerlidir.
            if self.up.state != State::Idle {
                return;
            }
            if let State::New(r) | State::Ready(r) = &s {
                self.say(trf!("Better {} çıktı. Ayarlar'dan güncelleyebilirsiniz.", "Better {} is out. You can update in Settings.", r.name()));
            }
        }
        // Vazgeçilen indirmenin yolda kalan ilerleme iletisi ekranı geri çevirmesin.
        if matches!(s, State::Loading(..)) && !matches!(self.up.state, State::Loading(..)) {
            return;
        }
        self.up.state = s;
    }
    pub fn update_check(&mut self) {
        if matches!(self.up.state, State::Checking | State::Loading(..)) {
            return;
        }
        self.up.state = State::Checking;
        self.update_task(|_| check());
    }
    pub fn update_get(&mut self) {
        let State::New(r) = self.up.state.clone() else { return };
        self.up.stop = Arc::default();
        let stop = self.up.stop.clone();
        self.up.state = State::Loading(r.clone(), 0.0);
        self.update_task(move |tx| download(&r, &stop, tx));
    }
    pub fn update_stop(&mut self) {
        self.up.stop.store(true, Ordering::Relaxed);
    }
    pub fn update_run(&mut self) {
        let State::Ready(r) = self.up.state.clone() else { return };
        if !self.jobs.is_empty() {
            return self.oops(tr("Süren bir işlem var. Bitince güncelleyebilirsiniz.", "A task is still running. You can update when it finishes."));
        }
        // Dosya indirildikten sonra değişmiş olabilir; çalıştırmadan hemen önce yeniden doğrulanır.
        if !intact(&r) {
            self.up.state = State::New(r);
            return self.oops(tr("İndirilen dosya bulunamadı ya da değişmiş. Yeniden indirin.", "The downloaded file is missing or has changed. Download it again."));
        }
        let _ = self.st.save();
        // Çift tıklama ikinci bir kurulum başlatmasın; kurulum açılamadıysa yarım dakika sonra yeniden denenebilir.
        if self.up.launched.is_some_and(|t| t.elapsed().as_secs() < 30) {
            return self.say(tr("Güncelleme zaten başlatıldı, Better birazdan kapanıp açılacak.", "The update has already started; Better will close and reopen shortly."));
        }
        let open = self.last_open();
        match launch(&r.file(), open) {
            Ok(()) => {
                self.up.launched = Some(std::time::Instant::now());
                self.say(tr("Güncelleme başlıyor…", "Starting the update…"))
            }
            Err(e) => self.oops(e),
        }
    }
    pub fn update_card(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let mut y = self.p_note(x, y, w, &trf!("Kullandığınız sürüm: {VERSION}", "Your version: {VERSION}"));
        let mb = |r: &Release| (r.size as f64 / 1048576.0).round();
        match self.up.state.clone() {
            State::Idle => y = self.p_btns(x, y, w, &[b(tr("Güncellemeleri denetle", "Check for updates"), Act::UpCheck)]),
            State::Checking => {
                y = self.p_note(x, y + 6.0, w, tr("Denetleniyor…", "Checking…")) + 4.0;
            }
            State::Current => {
                y = self.p_note(x, y, w, tr("En son sürümü kullanıyorsunuz.", "You're using the latest version."));
                y = self.p_btns(x, y, w, &[b(tr("Yeniden denetle", "Check again"), Act::UpCheck)]);
            }
            State::New(r) => {
                y = self.p_note(x, y, w, &trf!("Better {} çıktı ({:.0} MB).", "Better {} is out ({:.0} MB).", r.name(), mb(&r)));
                y = if portable() {
                    let y = self.p_note(x, y, w, tr("Bu kopya kurulu değil. Yeni zip dosyasını indirme sayfasından alın.", "This copy isn't installed. Get the new zip file from the download page."));
                    self.p_btns(x, y, w, &[bo(tr("İndirme sayfasını aç", "Open download page"), Act::UpPage, true)])
                } else {
                    self.p_btns(x, y, w, &[bo(tr("İndir", "Download"), Act::UpGet, true), b(tr("Neler değişti?", "What's new?"), Act::UpPage)])
                };
            }
            State::Loading(r, p) => {
                y = self.p_note(x, y, w, &trf!("Better {} indiriliyor: %{:.0}", "Downloading Better {}: {:.0}%", r.name(), p * 100.0));
                let (f, c) = (self.g.theme.fill2, self.g.theme.accent);
                self.g.round(crate::gfx::r(x, y, w, 6.0), 3.0, f);
                self.g.round(crate::gfx::r(x, y, (w * p).max(6.0), 6.0), 3.0, c);
                y = self.p_btns(x, y + 16.0, w, &[b(tr("Vazgeç", "Cancel"), Act::UpStop)]);
            }
            State::Ready(r) => {
                y = self.p_note(x, y, w, &trf!("Better {} indirildi ve doğrulandı. Better kapanıp güncellenecek, sonra yeniden açılacak.", "Better {} was downloaded and verified. Better will close, update and reopen.", r.name()));
                y = self.p_btns(x, y, w, &[bo(tr("Kur ve yeniden başlat", "Install and restart"), Act::UpRun, true)]);
            }
            State::Fail(e) => {
                y = self.p_note(x, y, w, &e);
                y = self.p_btns(x, y, w, &[b(tr("Yeniden dene", "Try again"), Act::UpCheck), b(tr("İndirme sayfası", "Download page"), Act::UpPage)]);
            }
        }
        let on = self.st.num("oto_guncel", 0.0) > 0.0;
        y = self.p_toggle(x, y, w, tr("Günde bir kez kendiliğinden denetle", "Check automatically once a day"), on, Act::UpAuto);
        self.p_note(x, y + 2.0, w, tr("Denetim yalnızca GitHub'daki sürüm bilgisini okur.", "The check only reads the version info on GitHub."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const F: &str = "https://github.com/ruacoronal/better/releases/download/";
    fn json(tag: &str, url: &str, digest: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","draft":false,"body":"Yeni \"\u015fey\" \ud83c\udfb5\n","assets":[{{"name":"Better-9.9.9-x64.zip","size":1}},{{"name":"Better-Kurulum-9.9.9.exe","size":52509221,"digest":"{digest}","browser_download_url":"{url}"}}],"x":null,"n":[-1.5e2,[]]}}"#)
    }
    #[test]
    fn sha() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn versions() {
        assert_eq!(version("v1.10.0"), Some((1, 10, 0)));
        assert!(version("v1.10.0") > version("1.9.9"));
        assert_eq!((version("1.2"), version("1.2.3-beta"), version("")), (None, None, None));
    }
    #[test]
    fn release() {
        let (sha, url) = (format!("sha256:{}", "A".repeat(64)), format!("{F}v9.9.9/Better-Kurulum-9.9.9.exe"));
        let r = pick(&json("v9.9.9", &url, &sha), F).unwrap();
        assert_eq!((r.ver, r.size, r.sha.as_str()), ((9, 9, 9), 52509221, "a".repeat(64).as_str()));
        // Başka adres, eksik özet, eşleşmeyen dosya adı ve yarım yanıt geri çevrilir.
        assert!(pick(&json("v9.9.9", "https://github.com/baskasi/better/x.exe", &sha), F).is_err());
        assert!(pick(&json("v9.9.9", &url, ""), F).is_err());
        assert!(pick(&json("v9.9.8", &url, &sha), F).is_err());
        assert!(pick(&json("v9.9.9", &url, &sha)[..80], F).is_err());
        assert_eq!(Json::parse(&json("v1.0.0", "", "")).unwrap().at("body").str(), "Yeni \"şey\" 🎵\n");
    }
}
