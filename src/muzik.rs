//! Müzik ekranı: kapak, sözler, çalma sırası, ekolayzer, etiket düzenleyici ve ses araçları.
use crate::dil::{late, tr};
use crate::trf;
use crate::app::*;
use crate::audio::{self, Brief, Edit, Song, Wave, ALBUM, ARTIST, BANDS, FIELDS, TITLE, TRACK};
use crate::formats::Kind;
use crate::guvenli::Out;
use crate::gfx::*;
use crate::icons;
use crate::items::Item;
use crate::loader::Msg;
use crate::mpv::{Aud, AudFx};
use crate::shell;
use crate::ui::{b, bo, ease, Btn};
use crate::util::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TS: Ts = Ts::new(12.0, 400);
pub const EQ_HZ: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
pub const PRESETS: [(&str, [i8; 10]); 9] = [
    ("Düz", [0; 10]),
    ("Bas", [7, 6, 4, 2, 0, 0, 0, 0, 0, 0]),
    ("Tiz", [0, 0, 0, 0, 0, 1, 3, 5, 6, 7]),
    ("Vokal", [-3, -2, -1, 1, 3, 4, 4, 2, 0, -1]),
    ("Rock", [5, 4, 2, 0, -1, 0, 2, 3, 4, 4]),
    ("Pop", [-1, 1, 3, 4, 3, 1, 0, 0, 1, 1]),
    ("Klasik", [3, 3, 2, 0, 0, 0, -1, 1, 3, 4]),
    ("Elektronik", [6, 5, 2, 0, -2, 0, 1, 3, 5, 5]),
    ("Konuşma", [-8, -6, -2, 1, 3, 4, 4, 3, 0, -3]),
];
const FMTS: [(Aud, &str); 7] = [(Aud::Mp3, "MP3"), (Aud::M4a, "M4A"), (Aud::Opus, "Opus"), (Aud::Ogg, "OGG"), (Aud::Flac, "FLAC"), (Aud::Alac, "ALAC"), (Aud::Wav, "WAV")];

pub struct TagEdit {
    pub path: PathBuf,
    pub f: Vec<Field>,
    old: [String; 10],
}
impl TagEdit {
    fn new(p: &Path, s: &Song) -> TagEdit {
        TagEdit { path: p.into(), f: s.v.iter().map(|t| Field { text: t.clone(), caret: t.chars().count(), all: false }).collect(), old: s.v.clone() }
    }
    fn values(&self) -> [String; 10] {
        std::array::from_fn(|i| self.f[i].text.trim().to_string())
    }
    fn dirty(&self) -> bool {
        self.values() != self.old
    }
}
pub struct Music {
    /// `None`: arka planda okunuyor.
    pub songs: HashMap<PathBuf, Option<Result<Arc<Song>, String>>>,
    pub tags: HashMap<PathBuf, Brief>,
    asked: std::collections::HashSet<PathBuf>,
    pub wave: Option<(PathBuf, Option<Arc<Wave>>)>,
    bands: [f32; BANDS],
    side_y: f32,
    side_to: f32,
    side_max: f32,
    side_r: R,
    side_free: Option<Instant>,
    pub edit: Option<TagEdit>,
    pub focus: Option<usize>,
    order: Vec<usize>,
    /// mpv'ye önceden verilen sıradaki şarkı.
    pub queued: Option<String>,
    pub loud: Option<(PathBuf, (f64, f64, f64))>,
    pub sleep: Option<Instant>,
    pub sleep_end: bool,
    pub karaoke: bool,
    pub pitch: f32,
    fmt: Aud,
    kbps: u32,
    level: bool,
    mono: bool,
    fade: bool,
    pub fs: Option<crate::smtc::Smtc>,
    /// Ekolayzer çubuklarının dikey yeri ve boyu.
    pub eq_y: (f32, f32),
    pub tuned: Option<Instant>,
    key_at: Option<(u8, Instant)>,
}
impl Default for Music {
    fn default() -> Self {
        Music {
            songs: HashMap::new(),
            tags: HashMap::new(),
            asked: Default::default(),
            wave: None,
            bands: [0.0; BANDS],
            side_y: 0.0,
            side_to: 0.0,
            side_max: 0.0,
            side_r: r(0.0, 0.0, 0.0, 0.0),
            side_free: None,
            edit: None,
            focus: None,
            order: vec![],
            queued: None,
            loud: None,
            sleep: None,
            sleep_end: false,
            karaoke: false,
            pitch: 0.0,
            fmt: Aud::Mp3,
            kbps: 256,
            level: false,
            mono: false,
            fade: false,
            fs: None,
            eq_y: (0.0, 1.0),
            tuned: None,
            key_at: None,
        }
    }
}
/// Büyük kapağın küçük resim anahtarı.
fn big(p: &str) -> String {
    format!("|{p}")
}
fn stem(it: &Item) -> String {
    if it.url { it.title.clone() } else { it.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }
}
impl App {
    /// Müzik ekranı mı açık?
    pub fn music(&self) -> bool {
        self.video && self.kind() == Kind::Audio
    }
    pub fn song(&self) -> Option<Arc<Song>> {
        self.mu.songs.get(&self.item()?.path)?.as_ref()?.as_ref().ok().cloned()
    }
    /// Başlık, sanatçı ve albüm; etiket yoksa dosya adından, yayında yayının kendisinden.
    pub fn song_names(&self) -> (String, String, String) {
        let Some(it) = self.item() else { return Default::default() };
        let mut v = [String::new(), String::new(), String::new()];
        if let Some(s) = self.song() {
            v = [s.v[TITLE].clone(), s.v[ARTIST].clone(), s.v[ALBUM].clone()];
        } else if let Some(m) = self.p.v.get("metadata").filter(|_| self.shown) {
            // lofty'nin tanımadığı türlerde (WMA, DTS…) ve yayınlarda mpv'nin okuduğu bilgiler
            if let crate::mpv::Val::Map(l) = m {
                for (i, k) in ["title", "artist", "album"].iter().enumerate() {
                    if let Some((_, x)) = l.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)) {
                        v[i] = x.str().to_string();
                    }
                }
                if let (true, Some((_, x))) = (v[0].is_empty(), l.iter().find(|(n, _)| n == "icy-title")) {
                    v[0] = x.str().to_string();
                }
            }
        }
        if v[0].is_empty() {
            let n = audio::from_name(&stem(it));
            v[0] = n.2;
            if v[1].is_empty() {
                v[1] = n.1;
            }
        }
        let [a, b, c] = v;
        (a, b, c)
    }
    /// Şarkı açıldığında: etiketler, dalga biçimi, tekrar ayarı.
    pub fn song_opened(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        self.mu.edit = None;
        self.mu.focus = None;
        (self.mu.side_y, self.mu.side_to, self.mu.side_free) = (0.0, 0.0, None);
        self.p.set("loop-file", if self.st.num("tekrar", 0.0) as i32 == 2 { "inf" } else { "no" });
        if it.url {
            return;
        }
        self.ask_song(&it.path);
        if self.mu.wave.as_ref().is_none_or(|w| w.0 != it.path) {
            self.mu.wave = None;
        }
    }
    pub fn ask_song(&mut self, p: &Path) {
        if self.mu.songs.contains_key(p) {
            return;
        }
        if self.mu.songs.len() > 300 {
            self.mu.songs.clear();
        }
        self.mu.songs.insert(p.into(), None);
        self.read_song(p);
    }
    /// Etiketleri (yeniden) okur; yenisi gelene dek eskisi görünür.
    pub fn read_song(&mut self, p: &Path) {
        let (tx, p) = (self.tx.clone(), p.to_path_buf());
        self.bg.push(900, 0, move || {
            let s = audio::read(&p);
            tx.send(Msg::Song(p, s));
        });
    }
    /// Dalga biçimi, süre belli olunca bir kez istenir.
    fn ask_wave(&mut self, dur: f64) {
        let Some(it) = self.item().filter(|i| !i.url) else { return };
        if self.mu.wave.is_some() || dur <= 0.0 {
            return;
        }
        let (p, tx) = (it.path.clone(), self.tx.clone());
        self.mu.wave = Some((p.clone(), None));
        std::thread::spawn(move || {
            let w = std::panic::catch_unwind(|| audio::wave(&p, dur)).unwrap_or_else(|_| Err(String::new()));
            tx.send(Msg::Wave(p, w));
        });
    }
    pub fn on_song(&mut self, p: PathBuf, s: Result<Song, String>) {
        if let (Some(e), Ok(s)) = (&self.mu.edit, &s) {
            if e.path == p && !e.dirty() {
                self.mu.edit = Some(TagEdit::new(&p, s));
            }
        }
        if let Ok(s) = &s {
            self.mu.tags.insert(p.clone(), Brief::of(s));
        }
        self.mu.songs.insert(p.clone(), Some(s.map(Arc::new)));
        if self.item().is_some_and(|i| i.path == p) {
            self.now_playing();
        }
    }
    /// Sıradaki için kısa bilgi; görünenler arka planda okunur.
    pub fn brief_of(&mut self, p: &Path) -> Option<Brief> {
        if let Some(b) = self.mu.tags.get(p) {
            return Some(b.clone());
        }
        if self.mu.asked.insert(p.into()) {
            let (tx, p) = (self.tx.clone(), p.to_path_buf());
            self.bg.push(500, 0, move || {
                let b = audio::brief(&p).unwrap_or_default();
                tx.send(Msg::Index(HashMap::from([(p, b)])));
            });
        }
        None
    }

    // ---------------------------------------------------------------- sıra
    fn sequence(&mut self) -> Vec<usize> {
        let v: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].kind == Kind::Audio).collect();
        if self.st.num("karistir", 0.0) <= 0.0 {
            return v;
        }
        let mut have = self.mu.order.clone();
        have.sort();
        if have != v {
            // Fisher–Yates; çalan şarkı başa gelir, sıra tur bitene kadar sabit kalır.
            let mut o = v;
            let mut s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
            for i in (1..o.len()).rev() {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                o.swap(i, (s % (i as u64 + 1)) as usize);
            }
            if let Some(k) = o.iter().position(|x| *x == self.idx) {
                o.swap(0, k);
            }
            self.mu.order = o;
        }
        self.mu.order.clone()
    }
    /// Önceki/sonraki şarkı. `wrap` uçlarda başa döner.
    pub fn neighbor(&mut self, d: i32, wrap: bool) -> Option<usize> {
        let v = self.sequence();
        let at = v.iter().position(|i| *i == self.idx)? as i32 + d;
        let n = v.len() as i32;
        if n < 2 || !wrap && !(0..n).contains(&at) { None } else { Some(v[at.rem_euclid(n) as usize]) }
    }
    pub fn music_step(&mut self, d: i32) {
        // Şarkının ortasındayken "önceki" önce başa sarar.
        if d < 0 && self.p.num("time-pos") > 3.0 {
            return self.p.seek(0.0);
        }
        match self.neighbor(d, true) {
            Some(i) => self.show(i),
            None => self.p.seek(0.0),
        }
    }
    /// Bitince çalacak şarkıyı mpv'ye önceden verir: iki parça arasında boşluk olmaz.
    pub fn requeue(&mut self) {
        if !self.music() || !self.p.loaded {
            return;
        }
        let rep = self.st.num("tekrar", 0.0) as i32;
        let next = if self.st.num("siradaki", 1.0) <= 0.0 || rep == 2 || self.mu.sleep_end { None } else { self.neighbor(1, rep == 1) };
        let it = next.map(|i| self.items[i].clone());
        let key = it.as_ref().map(|i| i.key());
        if key == self.mu.queued {
            return;
        }
        let start = it.as_ref().and_then(|i| self.resume_at(i));
        self.p.queue(it.as_ref(), start);
        self.mu.queued = key;
    }
    /// mpv sıradaki şarkıya kendiliğinden geçti; ekranı ona uydur.
    pub fn advanced(&mut self) {
        let Some(k) = self.mu.queued.take() else { return };
        let Some(i) = self.items.iter().position(|i| i.key() == k) else { return };
        self.dir = 1;
        self.idx = i;
        self.menu = None;
        let it = self.items[i].clone();
        self.p.adopt(&it);
        self.song_opened();
    }
    pub fn now_playing(&mut self) {
        let (t, a, al) = self.song_names();
        let Some(it) = self.item().cloned().filter(|_| self.video) else { return };
        if self.mu.fs.is_none() && !hidden() {
            self.mu.fs = crate::smtc::Smtc::new(self.hwnd, &self.tx);
        }
        let t = if it.kind == Kind::Audio { t } else { it.title.clone() };
        if let Some(s) = &mut self.mu.fs {
            s.show(&it, &t, &a, &al);
        }
    }
    /// Listede geçilecek şarkı kalmadı.
    pub fn song_ended(&mut self) {
        if std::mem::take(&mut self.mu.sleep_end) {
            return self.say(tr("Uyku zamanlayıcısı: şarkı bitti, duruldu", "Sleep timer: the song ended, playback stopped"));
        }
        if self.st.num("siradaki", 1.0) <= 0.0 {
            return;
        }
        let rep = self.st.num("tekrar", 0.0) as i32;
        match self.neighbor(1, rep == 1) {
            Some(i) => self.show(i),
            None if rep == 1 => {
                self.p.seek(0.0);
                self.p.set("pause", "no");
            }
            None => {}
        }
    }
    /// Ortam tuşu hem pencereye hem Windows ortam denetimlerine gelebilir; ikincisi yok sayılır.
    pub fn media_key(&mut self, src: u8, a: Act) {
        if self.mu.key_at.is_some_and(|(s, t)| s != src && t.elapsed().as_millis() < 300) {
            return;
        }
        self.mu.key_at = Some((src, Instant::now()));
        if src == 0 || self.video {
            self.act(a);
        }
    }
    /// Kitaplıktaki şarkıların etiketlerini arka planda okur.
    pub fn index_music(&mut self) {
        let v: Vec<(PathBuf, u64, u64)> = self.home.lib.music.iter().map(|i| (i.path.clone(), i.size, i.time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()))).collect();
        if v.is_empty() {
            return;
        }
        let (tx, cache) = (self.tx.clone(), self.st.path.with_file_name("muzik.tsv"));
        self.bg.push(-10, 0, move || tx.send(Msg::Index(audio::index(&v, &cache))));
    }
    /// Uyku zamanlayıcısı dolduysa duraklatır.
    pub fn check_sleep(&mut self) {
        if self.mu.sleep.is_some_and(|t| Instant::now() >= t) {
            self.mu.sleep = None;
            self.p.set("pause", "yes");
            self.say(tr("Uyku zamanlayıcısı doldu, duraklatıldı", "Sleep timer finished, playback paused"));
        }
    }

    // ---------------------------------------------------------------- çizim
    /// Zemin: kapağın kendisi, sahne katmanında bulanıklaşır.
    pub fn music_scene(&mut self) -> bool {
        let Some(k) = self.cover_key() else { return false };
        let (w, h) = self.g.size();
        self.want.insert(k.clone());
        if let Some(Thumb::Ok(i, _)) = self.thumbs.get(&k) {
            self.g.cover(i, r(-w * 0.1, -h * 0.1, w * 1.2, h * 1.2), 0.0, 1.0);
            return true;
        }
        false
    }
    fn cover_key(&self) -> Option<String> {
        let it = self.item()?;
        if it.url { (!it.logo.is_empty()).then(|| it.logo.clone()) } else { Some(big(&it.key())) }
    }
    pub fn paint_music(&mut self) {
        let (w, h) = self.g.size();
        let vw = w - self.panel_a * (PANEL + 12.0);
        let k = if self.full { self.chrome } else { 1.0 };
        let dur = self.p.num("duration");
        self.ask_wave(dur);
        let (top, bot) = (TOP + 10.0, h - 20.0 - 118.0 * k);
        let side = self.st.num("muzik_yan", 0.0) as i32;
        let wide = vw >= 720.0;
        let split = side > 0 && wide;
        // Dar pencerede yan bölüm kapağın yerine geçer.
        if side == 0 || wide {
            let col = if split { r(0.0, top, vw * 0.46, bot - top) } else { r(0.0, top, vw, bot - top) };
            self.paint_now(col);
        }
        if side > 0 {
            let a = if split { r(vw * 0.46 + 8.0, top + 6.0, vw * 0.54 - 32.0, bot - top - 12.0) } else { r(20.0, top, vw - 40.0, bot - top) };
            self.mu.side_r = a;
            if side == 1 { self.paint_lyrics(a) } else { self.paint_queue(a) }
        } else {
            self.mu.side_r = r(0.0, 0.0, 0.0, 0.0);
        }
    }
    fn paint_now(&mut self, a: R) {
        let (t, ar, al) = self.song_names();
        let bars = self.st.num("tayf", 1.0) > 0.0;
        let text = 92.0 + if bars { 58.0 } else { 0.0 };
        let s = (a.h - text - 16.0).min(a.w - 72.0).clamp(60.0, 460.0);
        let y0 = a.y + ((a.h - s - text) / 2.0).max(0.0);
        // Duraklatınca kapak hafifçe küçülür.
        let id = crate::loader::hash(&"kapak-boyu");
        let to = if self.p.flag("pause") { 0.88 } else { 1.0 };
        let dt = self.dt;
        let q = self.fx.entry(id).or_insert(to);
        if ease(q, to, dt, 9.0) {
            self.busy = true;
        }
        let z = s * *q;
        let c = r(a.cx() - z / 2.0, y0 + (s - z) / 2.0, z, z);
        self.g.shadow(c, 18.0, 34.0, 0.42);
        let key = self.cover_key().unwrap_or_default();
        if !matches!(self.thumbs.get(&key), Some(Thumb::Ok(..))) {
            self.g.round(c, 18.0, WHITE.a(0.14));
            self.g.text(icons::MUSIC, c, Ts::fill(z * 0.34), WHITE.a(0.9));
        } else {
            self.thumb_key(&key, Kind::Audio, c, 18.0, 1.0, true);
        }
        self.g.edge(c, 18.0, 1.0);
        let y = y0 + s + 16.0;
        let tr = r(a.x + 30.0, y, a.w - 60.0, 32.0);
        self.g.text(&t, tr, Ts::new(22.0, 650).c(), WHITE.a(0.97));
        let sub = [ar, al].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
        self.g.text(&sub, r(tr.x, y + 33.0, tr.w, 22.0), Ts::new(14.0, 450).c(), WHITE.a(0.68));
        if bars {
            let bw = s.max(220.0).min(a.w - 60.0);
            self.paint_bands(r(a.cx() - bw / 2.0, y + 70.0, bw, 44.0));
        }
    }
    fn paint_bands(&mut self, a: R) {
        let on = !self.p.flag("pause") && self.shown;
        let now = self.p.now();
        let w = self.mu.wave.as_ref().filter(|w| self.item().is_some_and(|i| i.path == w.0)).and_then(|w| w.1.clone());
        let b = match (&w, on) {
            (Some(w), true) => w.bands(now),
            _ => [0.0; BANDS],
        };
        let step = a.w / BANDS as f32;
        for (i, v) in b.iter().enumerate() {
            let dt = self.dt;
            let q = &mut self.mu.bands[i];
            // Hızlı yükselir, yavaş iner.
            // Pencere arkadayken tam kare hızında çizmek gereksiz pil harcar.
            if (ease(q, *v, dt, if *v > *q { 34.0 } else { 9.0 }) || on && w.is_some()) && self.active {
                self.busy = true;
            }
            let h = 3.0 + (a.h - 3.0) * *q;
            self.g.round(r(a.x + step * i as f32 + step * 0.2, a.bottom() - h, step * 0.6, h), (step * 0.3).min(h / 2.0), WHITE.a(0.30 + 0.45 * *q));
        }
    }
    fn side_scroll(&mut self, auto: Option<f32>) {
        if self.mu.side_free.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            self.mu.side_free = None;
        }
        if let (None, Some(y)) = (self.mu.side_free, auto) {
            self.mu.side_to = y;
        }
        self.mu.side_to = self.mu.side_to.clamp(0.0, self.mu.side_max);
        let (to, dt) = (self.mu.side_to, self.dt);
        if ease(&mut self.mu.side_y, to, dt, 9.0) {
            self.busy = true;
        }
    }
    /// Sözler ya da sıra üzerinde tekerlek; başka yerde ses düzeyini değiştirir.
    pub fn music_wheel(&mut self, d: f32) -> bool {
        if !self.music() || !self.mu.side_r.has(self.mouse) {
            return false;
        }
        self.mu.side_free = Some(Instant::now());
        self.mu.side_to = (self.mu.side_to - d * 90.0).clamp(0.0, self.mu.side_max);
        true
    }
    fn paint_lyrics(&mut self, a: R) {
        let v = self.song().map(|s| s.lyrics.clone()).unwrap_or_default();
        if v.is_empty() {
            self.g.text(icons::QUOTES, r(a.x, a.cy() - 76.0, a.w, 44.0), Ts::icon(34.0), WHITE.a(0.5));
            self.g.text(tr("Söz bulunamadı", "No lyrics found"), r(a.x, a.cy() - 26.0, a.w, 26.0), Ts::new(17.0, 600).c(), WHITE.a(0.9));
            if self.song().is_some_and(|s| s.editable) {
                self.g.text(tr("Şarkıyla aynı adlı bir .lrc dosyası da kendiliğinden kullanılır.", "An .lrc file with the same name as the song is also used automatically."), r(a.x, a.cy() + 2.0, a.w, 22.0), Ts::new(12.5, 400).c(), WHITE.a(0.6));
                self.tbtn(r(a.cx() - 80.0, a.cy() + 38.0, 160.0, 32.0), tr("Söz ekle…", "Add lyrics…"), Act::Panel(Tab::Tags), false, false);
            }
            return;
        }
        let timed = v[0].t.is_some();
        let now = self.p.now() + 0.15;
        let cur = if timed { v.iter().rposition(|l| l.t.unwrap_or(0.0) <= now) } else { None };
        let ts = if timed { Ts::new(if a.w > 420.0 { 23.0 } else { 19.0 }, 700).wrap() } else { Ts::new(16.0, 450).wrap() };
        let gap = if timed { 16.0 } else { 6.0 };
        let hs: Vec<f32> = v.iter().map(|l| if l.s.is_empty() { 18.0 } else { self.g.measure(&l.s, ts, a.w - 20.0).1 }).collect();
        let lead = if timed { a.h * 0.38 } else { 12.0 };
        let at = |i: usize| hs[..i].iter().map(|h| h + gap).sum::<f32>();
        self.mu.side_max = (lead + at(v.len()) + a.h * 0.4 - a.h).max(0.0);
        self.side_scroll(timed.then(|| cur.map_or(0.0, |i| at(i) + hs[i] / 2.0 + lead - a.h * 0.42)));
        self.g.clip(a);
        let mut y = a.y + lead - self.mu.side_y;
        for (i, l) in v.iter().enumerate() {
            let q = r(a.x + 10.0, y, a.w - 20.0, hs[i]);
            y += hs[i] + gap;
            if q.bottom() < a.y || q.y > a.bottom() {
                continue;
            }
            let act = l.t.map(|t| Act::SeekTo((t * 1000.0) as i64));
            let hv = act.as_ref().map_or(0.0, |x| self.hov(q, x).min(1.0));
            let on = Some(i) == cur;
            // Kenarlara doğru soluklaşır.
            let edge = ((q.cy() - a.y).min(a.bottom() - q.cy()) / (a.h * 0.16)).clamp(0.0, 1.0);
            let k = if !timed { 0.86 } else if on { 1.0 } else { 0.36 + 0.3 * hv };
            self.g.text(&l.s, q, ts, WHITE.a(k * edge));
            if let Some(x) = act.filter(|_| !l.s.is_empty()) {
                let t = q.y.max(a.y);
                self.hot(r(q.x, t, q.w, (q.bottom().min(a.bottom()) - t).max(0.0)), x, "");
            }
        }
        self.g.unclip();
    }
    fn paint_queue(&mut self, a: R) {
        let v = self.sequence();
        let rh = 54.0;
        let me = v.iter().position(|i| *i == self.idx).unwrap_or(0);
        self.g.text(&trf!("Çalma sırası  ·  {} / {}", "Play queue  ·  {} / {}", me + 1, v.len()), r(a.x + 10.0, a.y, a.w - 20.0, 26.0), Ts::new(14.0, 600), WHITE.a(0.9));
        let a = r(a.x, a.y + 32.0, a.w, a.h - 32.0);
        self.mu.side_max = (v.len() as f32 * rh - a.h).max(0.0);
        self.side_scroll(Some((me as f32 + 0.5) * rh - a.h * 0.4));
        self.g.clip(a);
        let lo = (self.mu.side_y / rh) as usize;
        for (n, i) in v.iter().enumerate().skip(lo).take((a.h / rh) as usize + 2) {
            let q = r(a.x, a.y + n as f32 * rh - self.mu.side_y, a.w, rh - 4.0);
            let it = self.items[*i].clone();
            let on = *i == self.idx;
            let hv = self.hov(q, &Act::Goto(*i)).min(1.0);
            self.g.round(q, 11.0, WHITE.a(if on { 0.20 } else { 0.09 * hv }));
            let b = if it.url { None } else { self.brief_of(&it.path) }.unwrap_or_default();
            let c = r(q.x + 6.0, q.y + 5.0, 40.0, 40.0);
            let key = if it.url { it.logo.clone() } else { it.key() };
            self.thumb_key(&key, Kind::Audio, c, 7.0, 1.0, true);
            // Etiketi olmayan dosyada "Sanatçı - Şarkı" adından yararlanılır.
            let n = audio::from_name(&stem(&it));
            let title = if b.title.is_empty() { n.2 } else { b.title };
            let artist = if b.artist.is_empty() { n.1 } else { b.artist };
            let tw = q.w - 122.0;
            self.g.text(&title, r(q.x + 56.0, q.y + 6.0, tw, 20.0), Ts::new(13.5, if on { 650 } else { 500 }), WHITE.a(0.95));
            self.g.text(&artist, r(q.x + 56.0, q.y + 26.0, tw, 18.0), Ts::new(11.5, 400), WHITE.a(0.6));
            if b.dur > 0.0 {
                self.g.text(&fmt_time(b.dur), r(q.right() - 62.0, q.y, 50.0, q.h), TS.r(), WHITE.a(0.6));
            }
            let t = q.y.max(a.y);
            self.hot(r(q.x, t, q.w, (q.bottom().min(a.bottom()) - t).max(0.0)), Act::Goto(*i), "");
        }
        self.g.unclip();
    }
    /// Alt çubuk: dalga biçimli zaman çizgisi ve denetimler.
    pub fn hud_music(&mut self, k: f32) {
        let (w, h) = self.g.size();
        let avail = w - self.panel_a * (PANEL + 12.0);
        let bw = 760f32.min(avail - 32.0);
        let a = r((avail - bw) / 2.0, h - 122.0, bw, 104.0);
        self.g.panel(a, 20.0, k, true);
        if k < 0.3 {
            return;
        }
        self.hot(a, Act::Block, "");
        let (t, d, ac, f2) = (self.g.theme.text, self.g.theme.dim, self.g.theme.accent, self.g.theme.fill2);
        let (mut pos, dur) = (self.p.now(), self.p.num("duration"));
        let s = r(a.x + 72.0, a.y + 9.0, bw - 144.0, 38.0);
        let drag = matches!(self.drag, Drag::Slide(Sl::Seek, _));
        if drag {
            pos = ((self.mouse.0 - s.x) / s.w).clamp(0.0, 1.0) as f64 * dur;
        }
        self.g.text(&fmt_time(pos), r(a.x + 14.0, s.y, 54.0, s.h), Ts::new(12.0, 500), t.fade(k));
        if dur > 0.0 {
            self.g.text(&format!("-{}", fmt_time(dur - pos)), r(a.right() - 70.0, s.y, 56.0, s.h), Ts::new(12.0, 500).r(), d.fade(k));
            let x = |v: f64| s.x + s.w * (v / dur).clamp(0.0, 1.0) as f32;
            let peaks = self.mu.wave.as_ref().filter(|w| self.item().is_some_and(|i| i.path == w.0)).and_then(|w| w.1.clone());
            let n = ((s.w / 4.0) as usize).clamp(20, audio::BINS);
            let step = s.w / n as f32;
            let px = x(pos);
            for i in 0..n {
                let v = peaks.as_ref().map_or(0.0, |p| p.peaks[i * audio::BINS / n..((i + 1) * audio::BINS / n).max(i * audio::BINS / n + 1)].iter().copied().fold(0.0, f32::max));
                let bh = 3.0 + 27.0 * v;
                let b = r(s.x + step * i as f32 + step * 0.18, s.cy() - bh / 2.0, step * 0.64, bh);
                let c = if b.cx() <= px { ac } else { f2 };
                self.g.round(b, (b.w / 2.0).min(bh / 2.0), c.fade(k));
            }
            if let (Some(p0), p1) = self.p.ab {
                let e = p1.unwrap_or(pos);
                self.g.round(r(x(p0), s.y + 1.0, (x(e) - x(p0)).max(2.0), s.h - 2.0), 5.0, C::hex(0xffd60a).a(0.22 * k));
                for m in [Some(p0), p1].into_iter().flatten() {
                    self.g.rect(r(x(m) - 1.0, s.y + 1.0, 2.0, s.h - 2.0), C::hex(0xffd60a).a(k));
                }
            }
            let ch: Vec<(f64, String)> = self.p.v.get("chapter-list").map(|l| l.list().iter().map(|c| (c.get("time").num(), c.get("title").str().to_string())).collect()).unwrap_or_default();
            for c in ch.iter().filter(|c| c.0 > 0.5) {
                self.g.rect(r(x(c.0) - 0.75, s.y + 2.0, 1.5, s.h - 4.0), t.fade(0.5 * k));
            }
            self.g.round(r(px - 1.0, s.y + 2.0, 2.0, s.h - 4.0), 1.0, t.fade(k));
            self.hot(s, Act::Slide(Sl::Seek), "");
            if s.has(self.mouse) && self.inside {
                let v = ((self.mouse.0 - s.x) / s.w) as f64 * dur;
                let mut l = fmt_time(v);
                if let Some(c) = ch.iter().rev().find(|c| c.0 <= v).filter(|c| !c.1.is_empty()) {
                    l = format!("{l}  {}", c.1);
                }
                let tw = self.g.measure(&l, TS, 300.0).0 + 16.0;
                let q = r((self.mouse.0 - tw / 2.0).clamp(4.0, w - tw - 4.0), a.y - 30.0, tw, 24.0);
                self.g.round(q, 7.0, BLACK.a(0.78 * k));
                self.g.text(&l, q, TS.c(), WHITE.a(k));
            }
        } else if self.shown {
            self.g.circle(a.right() - 62.0, s.cy(), 3.5, C::hex(0xff453a).a(k));
            self.g.text(tr("Canlı", "Live"), r(a.right() - 78.0, s.y, 64.0, s.h), Ts::new(12.0, 600).r(), t.fade(k));
            self.g.round(r(s.x, s.cy() - 2.0, s.w, 4.0), 2.0, f2.fade(k));
        }
        // düğmeler
        let (y, m) = (a.y + 55.0, a.cx());
        let many = self.items.iter().filter(|i| i.kind == Kind::Audio).take(2).count() > 1;
        self.ibtn(r(m - 21.0, y - 1.0, 42.0, 40.0), if self.p.flag("pause") { icons::PLAY } else { icons::PAUSE }, Act::Play, tr("Oynat/duraklat  Boşluk", "Play/pause  Space"), false, k);
        // Uzun kayıtlarda (sesli kitap, podcast) atlama düğmeleri daha kullanışlıdır.
        if dur > 1200.0 {
            self.ibtn(r(m - 62.0, y + 1.0, 36.0, 36.0), icons::GO_BACK, Act::Skip(-10), tr("10 saniye geri", "Back 10 seconds"), false, k);
            self.ibtn(r(m + 26.0, y + 1.0, 36.0, 36.0), icons::GO_FWD, Act::Skip(30), tr("30 saniye ileri", "Forward 30 seconds"), false, k);
        } else {
            self.ibtn(r(m - 62.0, y + 1.0, 36.0, 36.0), icons::PREV, Act::Prev, tr("Önceki  PgUp", "Previous  PgUp"), false, k);
            self.ibtn(r(m + 26.0, y + 1.0, 36.0, 36.0), icons::NEXT, Act::Next, tr("Sonraki  PgDn", "Next  PgDn"), false, k);
        }
        let rep = self.st.num("tekrar", 0.0) as i32;
        if many {
            let sh = self.st.num("karistir", 0.0) > 0.0;
            self.ibtn(r(m - 102.0, y + 1.0, 36.0, 36.0), icons::SHUFFLE, Act::Shuffle, tr("Karıştır  K", "Shuffle  K"), sh, k);
        }
        self.ibtn(r(m + 66.0, y + 1.0, 36.0, 36.0), if rep == 2 { icons::LOOP } else { icons::REPEAT }, Act::Loop, [tr("Tekrar kapalı  L", "Repeat off  L"), tr("Liste tekrarlanıyor  L", "Repeating the list  L"), tr("Şarkı tekrarlanıyor  L", "Repeating the song  L")][rep.clamp(0, 2) as usize], rep > 0, k);
        let mute = self.p.flag("mute") || self.vol <= 0.0;
        self.ibtn(r(a.x + 8.0, y + 1.0, 36.0, 36.0), if mute { icons::MUTE } else if self.vol < 34.0 { icons::VOL0 } else if self.vol < 67.0 { icons::VOL1 } else { icons::VOL2 }, Act::Mute, tr("Sesi kapat  M", "Mute  M"), false, k);
        let vw = (m - 110.0 - a.x - 60.0).min(100.0);
        if vw > 40.0 {
            self.track(r(a.x + 48.0, y + 9.0, vw, 20.0), Sl::Volume, if mute { 0.0 } else { self.vol / 130.0 }, 0.0, 4.0, k);
        }
        let mut rx = a.right() - 44.0;
        self.ibtn(r(rx, y + 1.0, 36.0, 36.0), if self.full { icons::UNFULL } else { icons::FULL }, Act::Full, tr("Tam ekran  F", "Full screen  F"), false, k);
        if bw > 520.0 {
            rx -= 38.0;
            let on = self.mu.sleep.is_some() || self.mu.sleep_end;
            self.ibtn(r(rx, y + 1.0, 36.0, 36.0), icons::MOON, Act::Menu(Menu::Sleep), tr("Uyku zamanlayıcısı", "Sleep timer"), on, k);
            let sp = self.p.num("speed").max(0.01);
            let l = format!("{}×", fmt_num(sp, if (sp * 10.0).fract().abs() > 0.01 { 2 } else if sp.fract() > 0.01 { 1 } else { 0 }));
            rx -= 52.0;
            let q = r(rx, y + 6.0, 48.0, 26.0);
            let hv = self.hov(q, &Act::Menu(Menu::Speed));
            let f = self.g.theme.fill;
            self.g.round(q, 7.0, f.fade(k * (0.8 + hv)));
            self.g.text(&l, q, Ts::new(12.0, 600).c(), if sp != 1.0 { ac.fade(k) } else { t.fade(k) });
            self.hot(q, Act::Menu(Menu::Speed), tr("Çalma hızı  [ ]", "Playback speed  [ ]"));
        }
    }

    // ---------------------------------------------------------------- paneller
    pub fn info_music(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let Some(i) = self.item().cloned() else { return y };
        let mut y = self.p_title(x, y - 6.0, w, tr("Şarkı", "Song"));
        let s = self.song();
        if let Some(s) = &s {
            for (l, v) in FIELDS.iter().zip(&s.v) {
                y = self.p_row(x, y, w, late(l), v);
            }
        } else {
            let (t, a, al) = self.song_names();
            for (l, v) in [(tr("Şarkı", "Song"), t), (tr("Sanatçı", "Artist"), a), (tr("Albüm", "Album"), al)] {
                y = self.p_row(x, y, w, l, &v);
            }
        }
        y = self.p_title(x, y, w, tr("Ses", "Sound"));
        y = self.p_row(x, y, w, tr("Süre", "Length"), &if self.p.num("duration") > 0.0 { fmt_time(self.p.num("duration")) } else { String::new() });
        y = self.p_row(x, y, w, tr("Kodek", "Codec"), &self.p.str("audio-codec-name").to_uppercase());
        if let Some(a) = self.p.v.get("audio-params").cloned() {
            let ch = match a.get("channel-count").int() { 0 => String::new(), 1 => "Mono".into(), 2 => "Stereo".into(), 6 => "5.1".into(), 8 => "7.1".into(), n => trf!("{n} kanal", "{n} channels") };
            y = self.p_row(x, y, w, tr("Kanallar", "Channels"), &ch);
            if s.is_none() {
                y = self.p_row(x, y, w, tr("Örnekleme", "Sample rate"), &format!("{} kHz", fmt_num(a.get("samplerate").num() / 1000.0, 1)));
            }
        }
        for (l, v) in s.iter().flat_map(|s| s.facts.clone()) {
            y = self.p_row(x, y, w, &l, &v);
        }
        let now = self.p.int("audio-bitrate");
        if now > 0 {
            y = self.p_row(x, y, w, tr("Şu anki bit hızı", "Current bitrate"), &crate::player::fmt_rate(now));
        }
        if let Some((_, (i, tp, lra))) = self.mu.loud.clone().filter(|l| l.0 == i.path) {
            y = self.p_row(x, y, w, tr("Ölçülen düzey", "Measured loudness"), &format!("{} LUFS", fmt_num(i, 1)));
            y = self.p_row(x, y, w, tr("Tepe", "Peak"), &format!("{} dBTP", fmt_num(tp, 1)));
            y = self.p_row(x, y, w, tr("Ses aralığı", "Loudness range"), &format!("{} LU", fmt_num(lra, 1)));
        }
        if i.size > 0 {
            y = self.p_title(x, y, w, tr("Dosya", "File"));
            y = self.p_row(x, y, w, tr("Tür", "Type"), &ext_of(&i.path).to_uppercase());
            y = self.p_row(x, y, w, tr("Boyut", "Size"), &fmt_size(i.size));
            y = self.p_row(x, y, w, tr("Değiştirilme", "Modified"), &fmt_date(i.time));
        }
        let v = if i.url { vec![b(tr("Adresi kopyala", "Copy address"), Act::Tool(Tool::CopyPath))] } else { vec![b(tr("Klasörde göster", "Show in folder"), Act::Tool(Tool::Reveal)), b(tr("Yolu kopyala", "Copy path"), Act::Tool(Tool::CopyPath))] };
        self.p_btns(x, y + 8.0, w, &v)
    }
    pub fn tags_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let Some(it) = self.item().cloned() else { return y };
        let mut y = y - 6.0;
        let s = match self.mu.songs.get(&it.path) {
            Some(Some(Ok(s))) => s.clone(),
            Some(None) => return self.p_note(x, y + 14.0, w, tr("Etiketler okunuyor…", "Reading tags…")),
            _ => return self.p_note(x, y + 14.0, w, if it.url { tr("Ağ yayınlarının etiketleri düzenlenemez.", "Tags of network streams can't be edited.") } else { tr("Bu ses türünün etiketleri düzenlenemiyor. Araçlar bölümünden MP3, FLAC ya da M4A'ya çevirip deneyebilirsiniz.", "Tags of this audio type can't be edited. You can convert it to MP3, FLAC or M4A in Tools and try again.") }),
        };
        if self.mu.edit.as_ref().is_none_or(|e| e.path != it.path) {
            self.mu.edit = Some(TagEdit::new(&it.path, &s));
        }
        y = self.p_title(x, y, w, tr("Bilgiler", "Details"));
        let half = (w - 8.0) / 2.0;
        // Kısa alanlar yan yana durur.
        for (i, n) in FIELDS.iter().enumerate() {
            let pair = matches!(i, 4..=7);
            let (cx, cw) = if pair { (x + if i % 2 == 1 { half + 8.0 } else { 0.0 }, half) } else { (x, w) };
            let d = self.g.theme.dim;
            self.g.text(late(n), r(cx + 2.0, y, cw, 16.0), Ts::new(11.0, 500), d);
            let q = r(cx, y + 17.0, cw, 30.0);
            let f = self.mu.edit.as_ref().unwrap().f[i].clone();
            let on = self.mu.focus == Some(i);
            self.field(q, &f, if i == TRACK { "3/12" } else { "" }, on);
            self.hot(q, Act::TagField(i), "");
            if !pair || i % 2 == 1 {
                y += 54.0;
            }
        }
        let dirty = self.mu.edit.as_ref().is_some_and(|e| e.dirty());
        self.tbtn(r(x, y, w * 0.6 - 4.0, 32.0), if dirty { tr("Dosyaya kaydet", "Save to file") } else { tr("Değişiklik yok", "No changes") }, if dirty { Act::TagSave } else { Act::Block }, false, dirty);
        self.tbtn(r(x + w * 0.6 + 4.0, y, w * 0.4 - 4.0, 32.0), tr("Geri al", "Undo"), Act::TagReset, false, false);
        y = self.p_btns(x, y + 40.0, w, &[b(tr("Dosya adından doldur", "Fill from file name"), Act::TagName)]);
        y = self.p_title(x, y, w, tr("Kapak", "Cover"));
        let mut v = vec![b(if s.cover { tr("Değiştir…", "Change…") } else { tr("Kapak ekle…", "Add cover…") }, Act::CoverPick)];
        if s.cover {
            v.push(b(tr("Dışa çıkar", "Export"), Act::CoverSave));
            v.push(b(tr("Kaldır", "Remove"), Act::CoverDrop));
        }
        y = self.p_btns(x, y, w, &v);
        y = self.p_title(x, y, w, tr("Sözler", "Lyrics"));
        let mut v = vec![b(tr("Panodan yapıştır", "Paste from clipboard"), Act::LrcPaste), b(tr("Dosyadan ekle…", "Add from file…"), Act::LrcOpen)];
        if !s.lyrics.is_empty() {
            v.push(b(tr("LRC olarak çıkar", "Export as LRC"), Act::LrcSave));
            v.push(b(tr("Kaldır", "Remove"), Act::LrcDrop));
        }
        y = self.p_btns(x, y, w, &v);
        self.p_note(x, y, w, tr("Zaman bilgisi olan sözler ([00:12.30] gibi) şarkıyla birlikte akar. Değişiklikler doğrudan dosyaya yazılır; ses verisine dokunulmaz.", "Lyrics with timing (like [00:12.30]) scroll along with the song. Changes are written straight to the file; the audio data isn't touched."))
    }
    pub fn sound_panel(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let on = |s: &Self, k: &str, d: f64| s.st.num(k, d) > 0.0;
        let mut y = self.p_title(x, y - 6.0, w, tr("Ekolayzer", "Equalizer"));
        let eq = on(self, "eq", 0.0);
        y = self.p_toggle(x, y, w, tr("Ekolayzeri kullan", "Use the equalizer"), eq, Act::Set("eq", !eq as i32));
        let k = if eq { 1.0 } else { 0.4 };
        let cw = w / 10.0;
        let (t, d, ac, f2) = (self.g.theme.text, self.g.theme.dim, self.g.theme.accent, self.g.theme.fill2);
        self.mu.eq_y = (y + 16.0, 124.0);
        for (i, hz) in EQ_HZ.iter().enumerate() {
            let q = r(x + cw * i as f32, y + 16.0, cw, 124.0);
            let (v, _) = self.sl_get(Sl::Eq(i as u8));
            let db = (v - 0.5) * 24.0;
            let act = Act::Slide(Sl::Eq(i as u8));
            let h = self.hov(q, &act).min(1.0);
            self.g.text(&format!("{db:+.0}").replace("+0", "0").replace("-0", "0"), r(q.x - 4.0, y, cw + 8.0, 14.0), Ts::new(10.0, 500).c(), d.fade(k));
            self.g.round(r(q.cx() - 2.0, q.y, 4.0, q.h), 2.0, f2.fade(k));
            let yy = q.y + q.h * (1.0 - v);
            let (y0, y1) = (yy.min(q.cy()), yy.max(q.cy()));
            self.g.round(r(q.cx() - 2.0, y0, 4.0, (y1 - y0).max(1.0)), 2.0, ac.fade(k));
            self.g.circle(q.cx(), yy + 0.8, 7.6 + h, BLACK.a(0.22));
            self.g.circle(q.cx(), yy, 7.0 + h, WHITE.a(k.max(0.75)));
            self.g.text(hz, r(q.x - 4.0, q.bottom() + 6.0, cw + 8.0, 14.0), Ts::new(10.0, 500).c(), d.fade(k));
            self.hot(r(q.x, q.y - 4.0, q.w, q.h + 8.0), act, "");
        }
        let _ = t;
        y += 172.0;
        let cur: [i8; 10] = std::array::from_fn(|i| self.st.num(EQ[i], 0.0).round() as i8);
        let v: Vec<Btn> = PRESETS.iter().enumerate().map(|(i, p)| bo(late(p.0), Act::EqPreset(i as u8), eq && p.1 == cur)).collect();
        y = self.p_btns(x, y, w, &v);
        y = self.p_title(x, y, w, tr("Şarkılar arası ses farkı", "Loudness between songs"));
        let rg = self.st.num("rg", 0.0) as usize;
        let v: Vec<Btn> = [tr("Kapalı", "Off"), tr("Şarkı", "Song"), tr("Albüm", "Album")].iter().enumerate().map(|(i, n)| bo(*n, Act::Set("rg", i as i32), rg == i)).collect();
        self.seg(r(x, y, w, 30.0), &v);
        y = self.p_note(x, y + 38.0, w, tr("Dosyada kayıtlı düzey bilgisini (ReplayGain) kullanır. Yoksa Araçlar bölümünden ölçüp ekleyebilirsiniz.", "Uses the loudness info stored in the file (ReplayGain). If there is none, you can measure and add it in Tools."));
        y = self.p_title(x, y, w, tr("Efektler", "Effects"));
        y = self.p_slider(x, y, w, tr("Denge", "Balance"), Sl::Balance);
        y = self.p_slider(x, y, w, tr("Perde", "Pitch"), Sl::Pitch);
        for (l, key) in [(tr("Kulaklık için yumuşat", "Soften for headphones"), "capraz"), ("Mono", "mono"), (tr("Ses düzeyini dengele (gece modu)", "Even out loudness (night mode)"), "ses_esitle")] {
            let v = on(self, key, 0.0);
            y = self.p_toggle(x, y, w, l, v, Act::Set(key, !v as i32));
        }
        let ka = self.mu.karaoke;
        y = self.p_toggle(x, y, w, tr("Vokali azalt (karaoke)", "Reduce vocals (karaoke)"), ka, Act::Karaoke);
        y = self.p_title(x, y, w, tr("Çıkış", "Output"));
        let dev = self.devices().into_iter().find(|d| d.2).map_or(tr("Windows varsayılanı", "Windows default").into(), |d| d.1);
        y = self.p_btns(x, y, w, &[b(dev, Act::Menu(Menu::Device))]);
        let tf = on(self, "tayf", 1.0);
        y = self.p_toggle(x, y, w, tr("Hareketli ses çubukları", "Moving sound bars"), tf, Act::Set("tayf", !tf as i32));
        let n = on(self, "siradaki", 1.0);
        self.p_toggle(x, y, w, tr("Bitince sıradakine geç", "Play next when finished"), n, Act::Set("siradaki", !n as i32))
    }
    /// Ses aygıtları: (mpv adı, görünen ad, seçili mi).
    pub fn devices(&self) -> Vec<(String, String, bool)> {
        let cur = self.st.get("ses_aygit").unwrap_or("auto").to_string();
        let mut v = vec![("auto".to_string(), tr("Windows varsayılanı", "Windows default").to_string(), cur == "auto")];
        for d in self.p.v.get("audio-device-list").map_or(&[][..], |l| l.list()) {
            let n = d.get("name").str();
            if n.starts_with("wasapi/") {
                v.push((n.into(), d.get("description").str().into(), n == cur));
            }
        }
        if !v.iter().any(|d| d.2) {
            v[0].2 = true;
        }
        v
    }
    pub fn tools_music(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let url = self.item().is_none_or(|i| i.url);
        let mut y = self.p_title(x, y - 6.0, w, tr("Kes", "Cut"));
        let (a, z) = self.p.ab;
        let s = |v: Option<f64>| v.map_or("—".into(), |v| format!("{}.{:02}", fmt_time(v), (v.fract() * 100.0) as i32));
        y = self.p_btns(x, y, w, &[bo(format!("A  {}", s(a)), Act::AbSet(0), a.is_some()), bo(format!("B  {}", s(z)), Act::AbSet(1), z.is_some()), b(tr("Temizle", "Clear"), Act::AbSet(2))]);
        let ab = a.is_some() && z.is_some();
        y = self.p_note(x, y, w, if ab { tr("Seçili aralık tekrarlanıyor. Kesme ve dönüştürme yalnız bu aralığa uygulanır.", "The selected range is repeating. Cutting and converting apply only to this range.") } else { tr("Çalarken A ve B ile başlangıcı ve sonu işaretleyin.", "While playing, mark the start and end with A and B.") });
        if ab && !url {
            y = self.p_btns(x, y, w, &[b(tr("Aralığı ayrı dosya yap…", "Save the range as a file…"), Act::ACut)]);
            y = self.p_note(x, y, w, tr("Kalite kaybı olmadan keser, özgün dosya değişmez.", "Cuts without quality loss; the original stays unchanged."));
        }
        y = self.p_title(x, y, w, tr("Dönüştür", "Convert"));
        let (f, k) = (self.mu.fmt, self.mu.kbps);
        let v: Vec<Btn> = FMTS.iter().map(|(q, n)| bo(*n, Act::AudFmt(*q), f == *q)).collect();
        y = self.p_btns(x, y, w, &v);
        if f.lossless() {
            y = self.p_note(x, y, w, tr("Kayıpsız biçim. Kayıplı bir kaynağın kalitesi artmaz, yalnız dosya büyür.", "Lossless format. It won't improve a lossy source, only make the file larger."));
        } else {
            let v: Vec<Btn> = [96, 128, 192, 256, 320].iter().map(|q| bo(q.to_string(), Act::AudRate(*q), k == *q)).collect();
            self.seg(r(x, y, w, 30.0), &v);
            y = self.p_note(x, y + 36.0, w, tr("kb/sn. Yüksek değer daha iyi ses ve daha büyük dosya demektir.", "kb/s. A higher value means better sound and a larger file."));
        }
        for (i, l, on) in [(0, tr("Ses düzeyini eşitle (−14 LUFS)", "Normalize loudness (−14 LUFS)"), self.mu.level), (1, tr("Baştan ve sondan yumuşat", "Fade in and out"), self.mu.fade), (2, tr("Mono yap", "Convert to mono"), self.mu.mono)] {
            y = self.p_toggle(x, y, w, l, on, Act::AudOpt(i));
        }
        self.tbtn(r(x, y + 4.0, w, 34.0), &trf!("{} olarak kaydet…", "Save as {}…", FMTS.iter().find(|q| q.0 == f).unwrap().1), Act::AConv, false, true);
        y += 46.0;
        let n = self.items.iter().filter(|i| i.kind == Kind::Audio && !i.url).count();
        if n > 1 {
            y = self.p_btns(x, y, w, &[b(trf!("Listedeki {n} şarkıyı dönüştür…", "Convert {n} songs in the list…"), Act::AConvAll)]);
        }
        if !url {
            y = self.p_title(x, y, w, tr("Ses düzeyi", "Loudness"));
            let m = self.mu.loud.clone().filter(|l| self.item().is_some_and(|i| i.path == l.0)).map(|l| l.1);
            if let Some((i, tp, lra)) = m {
                y = self.p_row(x, y, w, tr("Ortalama", "Average"), &format!("{} LUFS", fmt_num(i, 1)));
                y = self.p_row(x, y, w, tr("Tepe", "Peak"), &format!("{} dBTP", fmt_num(tp, 1)));
                y = self.p_row(x, y, w, tr("Ses aralığı", "Loudness range"), &format!("{} LU", fmt_num(lra, 1)));
                y += 6.0;
            }
            let mut v = vec![b(if m.is_some() { tr("Yeniden ölç", "Measure again") } else { tr("Ölç", "Measure") }, Act::Measure)];
            if m.is_some() && self.song().is_some_and(|s| s.editable) {
                v.push(b(tr("Dosyaya kaydet (ReplayGain)", "Save to file (ReplayGain)"), Act::MeasureSave));
            }
            y = self.p_btns(x, y, w, &v);
        }
        y = self.p_title(x, y, w, tr("Liste", "List"));
        self.p_btns(x, y, w, &[b(tr("M3U8 olarak kaydet…", "Save as M3U8…"), Act::SaveList), b(tr("Kopyala", "Copy"), Act::Copy), b(tr("Birlikte aç…", "Open with…"), Act::Tool(Tool::OpenWith))])
    }

    // ---------------------------------------------------------------- komutlar
    /// Etiket alanı yazıyorsa tuşu o alır.
    pub fn tag_key(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        let Some(i) = self.mu.focus.filter(|_| self.panel == Some(Tab::Tags) && self.screen == Screen::View) else { return false };
        let n = FIELDS.len();
        if ctrl && vk == b'S' as u16 {
            self.act(Act::TagSave);
            return true;
        }
        if vk >= 0x70 && vk < 0x88 || ctrl && !matches!(vk, 0x56 | 0x41 | 0x43) {
            return false;
        }
        match vk {
            0x1B => self.mu.focus = None,
            0x0D => self.act(Act::TagSave),
            0x09 | 0x26 | 0x28 => {
                let back = vk == 0x26 || vk == 0x09 && shift;
                self.act(Act::TagField(if back { (i + n - 1) % n } else { (i + 1) % n }));
            }
            _ => {
                let paste = if ctrl && vk == b'V' as u16 { shell::paste_text(self.hwnd) } else { None };
                let Some(f) = self.mu.edit.as_mut().map(|e| &mut e.f[i]) else { return false };
                if let Some(t) = paste {
                    f.insert(t.trim());
                } else if ctrl && vk == b'A' as u16 {
                    f.all = true;
                } else if ctrl && vk == b'C' as u16 {
                    let t = f.text.clone();
                    shell::copy_text(self.hwnd, &t);
                } else {
                    f.key(vk);
                }
            }
        }
        true
    }
    pub fn tag_char(&mut self, c: char) -> bool {
        let Some(i) = self.mu.focus.filter(|_| self.panel == Some(Tab::Tags) && self.screen == Screen::View) else { return false };
        if let Some(e) = &mut self.mu.edit {
            e.f[i].insert(&c.to_string());
        }
        true
    }
    /// Etiketleri arka planda yazar; şarkı çalmaya devam eder.
    fn write_tags(&mut self, e: Edit, done: &'static str) {
        let Some(p) = self.item().filter(|i| !i.url).map(|i| i.path.clone()) else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| audio::edit(&p, &e))).unwrap_or_else(|_| Err(tr("Etiketler yazılamadı, dosya değiştirilmedi", "Tags couldn't be written; the file wasn't changed").into()));
            tx.send(Msg::Edited(p, r.map(|_| done.to_string())));
        });
    }
    pub fn on_edited(&mut self, p: PathBuf, r: Result<String, String>) {
        match r {
            Ok(m) => {
                self.say(m);
                let s = p.to_string_lossy().into_owned();
                self.thumbs.retain(|k, _| k.trim_start_matches('|') != s);
                self.last_want.clear();
                if self.mu.edit.as_ref().is_some_and(|e| e.path == p) {
                    self.mu.edit = None;
                }
                self.read_song(&p);
            }
            Err(e) => self.oops(e),
        }
    }
    pub fn music_act(&mut self, a: Act) {
        let path = self.item().filter(|i| !i.url).map(|i| i.path.clone());
        match a {
            Act::Side(n) => {
                let cur = self.st.num("muzik_yan", 0.0) as u8;
                self.st.set("muzik_yan", if cur == n { 0 } else { n });
                (self.mu.side_y, self.mu.side_to, self.mu.side_free) = (0.0, 0.0, None);
            }
            Act::Shuffle => {
                let on = self.st.num("karistir", 0.0) <= 0.0;
                self.st.set("karistir", on as i32);
                self.mu.order.clear();
                self.say(if on { tr("Karışık çalınıyor", "Shuffling") } else { tr("Sırayla çalınıyor", "Playing in order") });
                self.requeue();
            }
            Act::SeekTo(ms) => {
                self.mu.side_free = None;
                self.p.seek(ms as f64 / 1000.0)
            }
            Act::EqPreset(i) => {
                for (k, v) in EQ.iter().zip(PRESETS[i as usize].1) {
                    self.st.set(k, v);
                }
                self.st.set("eq", 1);
                self.live_opts();
            }
            Act::Karaoke => {
                self.mu.karaoke = !self.mu.karaoke;
                self.live_opts();
            }
            Act::Device(i) => {
                if let Some(d) = self.devices().get(i).cloned() {
                    self.st.set("ses_aygit", &d.0);
                    self.p.set("audio-device", &d.0);
                    self.say(trf!("Ses çıkışı: {}", "Audio output: {}", d.1));
                }
            }
            Act::Sleep(m) => {
                (self.mu.sleep, self.mu.sleep_end) = (None, false);
                match m {
                    0 => self.say(tr("Uyku zamanlayıcısı kapalı", "Sleep timer off")),
                    -1 => {
                        self.mu.sleep_end = true;
                        self.say(tr("Bu şarkı bitince duracak", "Playback will stop when this song ends"));
                    }
                    _ => {
                        self.mu.sleep = Some(Instant::now() + Duration::from_secs(m as u64 * 60));
                        self.say(trf!("{m} dakika sonra duraklatılacak", "Playback will pause in {m} minutes"));
                    }
                }
                self.requeue();
            }
            Act::TagField(i) => {
                self.mu.focus = Some(i);
                if let Some(f) = self.mu.edit.as_mut().map(|e| &mut e.f[i]) {
                    f.caret = f.text.chars().count();
                    f.all = !f.text.is_empty();
                }
                // Klavyeyle geçilen alan görünür kalsın.
                let row = if i < 4 { i } else if i < 8 { 4 + (i - 4) / 2 } else { i - 2 };
                let (y, h) = (36.0 + row as f32 * 54.0, self.panel_rect().h - 60.0);
                self.panel_y = self.panel_y.clamp((y + 70.0 - h).max(0.0), y.max(0.0));
            }
            Act::TagSave => {
                if let Some(v) = self.mu.edit.as_ref().filter(|e| e.dirty()).map(|e| e.values()) {
                    self.mu.focus = None;
                    self.write_tags(Edit { v: Some(v), ..Default::default() }, tr("Etiketler kaydedildi", "Tags saved"));
                }
            }
            Act::TagReset => {
                self.mu.edit = None;
                self.mu.focus = None;
            }
            Act::TagName => {
                let Some(p) = path else { return };
                let (no, artist, title) = audio::from_name(&p.file_stem().unwrap_or_default().to_string_lossy());
                if let Some(e) = &mut self.mu.edit {
                    for (i, v) in [(TITLE, title), (ARTIST, artist), (TRACK, no)] {
                        if !v.is_empty() {
                            e.f[i] = Field { caret: v.chars().count(), text: v, all: false };
                        }
                    }
                }
            }
            Act::CoverPick => {
                let Some(f) = shell::open_dialog(self.hwnd, shell::Pick::Image) else { return };
                match crate::decode::read_file(&f).and_then(|b| audio::fit_cover(&b)) {
                    Ok(b) => self.write_tags(Edit { cover: Some(b), ..Default::default() }, tr("Kapak eklendi", "Cover added")),
                    Err(e) => self.oops(trf!("Bu görsel kapak yapılamadı: {e}", "This picture couldn't be used as a cover: {e}")),
                }
            }
            Act::CoverDrop => self.write_tags(Edit { cover: Some(vec![]), ..Default::default() }, tr("Kapak kaldırıldı", "Cover removed")),
            Act::CoverSave => {
                let Some(p) = path else { return };
                self.job(tr("Kapak çıkarılıyor", "Extracting cover"), move |_, _| {
                    let d = audio::cover(&p).ok_or(tr("Kapak bulunamadı", "No cover found"))?;
                    let dst = Out::beside(&p, tr("-kapak", "-cover"), if d.starts_with(b"\x89PNG") { "png" } else { "jpg" }).write(&d).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))?;
                    Ok((trf!("{} oluşturuldu", "{} created", file_name(&dst)), Some(dst)))
                });
            }
            Act::LrcPaste => match shell::paste_text(self.hwnd).filter(|t| !t.trim().is_empty()) {
                Some(t) => self.write_tags(Edit { lyrics: Some(t), ..Default::default() }, tr("Sözler eklendi", "Lyrics added")),
                None => self.oops(tr("Panoda metin yok. Önce sözleri kopyalayın.", "There's no text on the clipboard. Copy the lyrics first.")),
            },
            Act::LrcOpen => {
                let Some(f) = shell::open_dialog(self.hwnd, shell::Pick::Lyrics) else { return };
                match std::fs::read(&f).map(|b| crate::playlist::decode_text(&b)) {
                    Ok(t) if !t.trim().is_empty() => self.write_tags(Edit { lyrics: Some(t), ..Default::default() }, tr("Sözler eklendi", "Lyrics added")),
                    _ => self.oops(tr("Bu dosyada söz bulunamadı", "No lyrics found in this file")),
                }
            }
            Act::LrcSave => {
                let (Some(p), Some(s)) = (path, self.song()) else { return };
                match Out::beside(&p, "", "lrc").write(audio::to_lrc(&s.lyrics).as_bytes()) {
                    Ok(dst) => self.say(trf!("{} oluşturuldu", "{} created", file_name(&dst))),
                    Err(e) => self.oops(trf!("Kaydedilemedi: {e}", "Couldn't save: {e}")),
                }
            }
            Act::LrcDrop => {
                if path.is_some_and(|p| p.with_extension("lrc").is_file()) {
                    return self.oops(tr("Bu sözler yandaki .lrc dosyasından geliyor; kaldırmak için o dosyayı silin", "These lyrics come from the .lrc file next to the song; delete that file to remove them"));
                }
                self.write_tags(Edit { lyrics: Some(String::new()), ..Default::default() }, tr("Sözler kaldırıldı", "Lyrics removed"))
            }
            Act::AudFmt(f) => self.mu.fmt = f,
            Act::AudRate(k) => self.mu.kbps = k,
            Act::AudOpt(i) => {
                let q = [&mut self.mu.level, &mut self.mu.fade, &mut self.mu.mono].into_iter().nth(i as usize).unwrap();
                *q = !*q;
            }
            Act::AConv => self.audio_convert(),
            Act::AConvAll => self.audio_convert_all(),
            Act::ACut => self.audio_cut(),
            Act::Measure => {
                let Some(p) = path else { return };
                self.job(tr("Ses düzeyi ölçülüyor", "Measuring loudness"), move |tx, id| {
                    let r = crate::mpv::loudness(&p, &|q| tx.send(Msg::Progress(id, q)))?;
                    tx.send(Msg::Loud(p, r));
                    Ok((trf!("Ortalama {} LUFS, tepe {} dBTP", "Average {} LUFS, peak {} dBTP", fmt_num(r.0, 1), fmt_num(r.1, 1)), None))
                });
            }
            Act::MeasureSave => {
                if let Some((_, (i, tp, _))) = self.mu.loud.clone().filter(|l| Some(&l.0) == path.as_ref()) {
                    // ReplayGain 2: hedef −18 LUFS
                    self.write_tags(Edit { gain: Some((-18.0 - i, 10f64.powf(tp / 20.0))), ..Default::default() }, tr("Ses düzeyi dosyaya kaydedildi", "Loudness saved to the file"));
                }
            }
            _ => {}
        }
    }
    fn fx_opts(&self) -> AudFx {
        let range = match self.p.ab {
            (Some(a), Some(b)) if b > a + 0.05 => Some((a, b)),
            _ => None,
        };
        AudFx { range, fade: if self.mu.fade { 3.0 } else { 0.0 }, level: self.mu.level, mono: self.mu.mono }
    }
    fn audio_convert(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        let dur = self.p.num("duration");
        if it.url && dur <= 0.0 {
            return self.oops(tr("Canlı yayın dönüştürülemez", "Live streams can't be converted"));
        }
        let (f, k, fx) = (self.mu.fmt, self.mu.kbps, self.fx_opts());
        let base = if it.url { shell::save_dir().join(format!("{}.x", safe_name(&it.title))) } else { it.path.clone() };
        let sug = sibling(&base, if fx.range.is_some() { tr("-kesit", "-clip") } else { "" }, f.ext());
        let Some(dst) = self.ask_save(&it.path, &sug, &f.ext().to_uppercase(), f.ext()) else { return };
        self.job(tr("Dönüştürülüyor", "Converting"), move |tx, id| {
            let dst = crate::mpv::convert_audio(&it.path, &dst, f, k, fx, dur, &|p| tx.send(Msg::Progress(id, p)))?;
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((trf!("Kaydedildi: {}, {}", "Saved: {}, {}", file_name(&dst), fmt_size(n)), Some(dst)))
        });
    }
    fn audio_convert_all(&mut self) {
        let v: Vec<PathBuf> = self.items.iter().filter(|i| i.kind == Kind::Audio && !i.url).map(|i| i.path.clone()).collect();
        let Some(dir) = shell::open_dialog(self.hwnd, shell::Pick::Folder) else { return };
        let (f, k, fx) = (self.mu.fmt, self.mu.kbps, AudFx { range: None, ..self.fx_opts() });
        self.job(tr("Şarkılar dönüştürülüyor", "Converting songs"), move |tx, id| {
            let (mut ok, mut bad) = (0, vec![]);
            for (i, p) in v.iter().enumerate() {
                let dst = Out::beside(&dir.join(p.file_name().unwrap_or_default()), "", f.ext());
                let dur = audio::brief(p).map_or(0.0, |b| b.dur);
                let step = |q: f32| tx.send(Msg::Progress(id, (i as f32 + q) / v.len() as f32));
                step(0.0);
                match crate::mpv::convert_audio(p, &dst, f, k, fx, dur, &step) {
                    Ok(_) => ok += 1,
                    Err(e) if e == crate::guvenli::STOPPED => return Err(trf!("Durduruldu, {ok} şarkı dönüştürülmüştü", "Stopped; {ok} songs had been converted")),
                    Err(_) => bad.push(file_name(p)),
                }
            }
            if ok == 0 {
                return Err(tr("Hiçbir şarkı dönüştürülemedi", "No songs could be converted").into());
            }
            let note = if bad.is_empty() { String::new() } else { trf!(", {} dosya çevrilemedi ({}…)", ", {} files couldn't be converted ({}…)", bad.len(), bad[0]) };
            Ok((trf!("{ok} şarkı dönüştürüldü{note}", "{ok} songs converted{note}"), Some(dir)))
        });
    }
    /// Aralığı aynı biçimde ayırır: kayıpsız türler yeniden kodlansa da birebir aynıdır, kayıplı türlerde paketler kopyalanır.
    fn audio_cut(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        let AudFx { range: Some(range), .. } = self.fx_opts() else { return self.oops(tr("Önce A ve B noktalarını işaretleyin", "Mark points A and B first")) };
        let e = ext_of(&it.path);
        let codec = self.p.str("audio-codec-name").to_lowercase();
        let bits = self.p.v.get("audio-params").map(|a| a.get("format").str().to_string()).unwrap_or_default();
        let re = match e.as_str() {
            "flac" => Some(Aud::Flac),
            "wav" | "wave" if bits.starts_with("s16") => Some(Aud::Wav),
            "m4a" if codec == "alac" => Some(Aud::Alac),
            _ => None,
        };
        let Some(dst) = self.ask_save(&it.path, &sibling(&it.path, tr("-kesit", "-clip"), &e), &e.to_uppercase(), &e) else { return };
        self.job(tr("Kesiliyor", "Cutting"), move |tx, id| {
            let pr = |p: f32| tx.send(Msg::Progress(id, p));
            let dst = match re {
                Some(f) => crate::mpv::convert_audio(&it.path, &dst, f, 0, AudFx { range: Some(range), ..Default::default() }, 0.0, &pr)?,
                None => {
                    let dst = crate::mpv::cut_audio(&it.path, &dst, range, pr)?;
                    let _ = audio::copy_tags(&it.path, &dst, Some(range));
                    dst
                }
            };
            let n = std::fs::metadata(&dst).map_or(0, |m| m.len());
            Ok((trf!("Kaydedildi: {}, {}", "Saved: {}, {}", file_name(&dst), fmt_size(n)), Some(dst)))
        });
    }
}
/// Ekolayzer ayar anahtarları.
pub const EQ: [&str; 10] = ["eq0", "eq1", "eq2", "eq3", "eq4", "eq5", "eq6", "eq7", "eq8", "eq9"];
/// mpv ses süzgeci zinciri; boşsa ses hiç işlenmez.
pub fn filters(s: &Settings, karaoke: bool) -> String {
    let n = |k: &str| s.num(k, 0.0);
    let mut f: Vec<String> = vec![];
    if n("eq") > 0.0 {
        let g: Vec<f64> = EQ.iter().map(|k| n(k).clamp(-12.0, 12.0)).collect();
        let top = g.iter().copied().fold(0.0, f64::max);
        if g.iter().any(|v| *v != 0.0) {
            // Yükseltilen bantlar sesi patlatmasın diye önce genel düzey indirilir.
            f.push(format!("volume={:.1}dB", -top));
            f.extend(g.iter().enumerate().filter(|(_, v)| **v != 0.0).map(|(i, v)| format!("equalizer=f={}:t=o:w=1:g={v:.1}", [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000][i])));
        }
    }
    let bal = n("denge").clamp(-1.0, 1.0);
    let mut st = vec![];
    if karaoke {
        // İki kanal aynı fazda: ters olsalardı mono ile birlikte ses tamamen kesilirdi.
        st.push("pan=stereo|c0=0.7*c0-0.7*c1|c1=0.7*c0-0.7*c1".to_string());
    }
    if n("capraz") > 0.0 {
        st.push("crossfeed".into());
    }
    if n("mono") > 0.0 {
        st.push("pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1".into());
    }
    if bal != 0.0 {
        st.push(format!("pan=stereo|c0={:.2}*c0|c1={:.2}*c1", 1.0 - bal.max(0.0), 1.0 + bal.min(0.0)));
    }
    if !st.is_empty() {
        f.push("aformat=channel_layouts=stereo".into());
        f.extend(st);
    }
    if n("ses_esitle") > 0.0 {
        f.push("dynaudnorm=f=250:g=15:p=0.9".into());
    }
    if f.is_empty() { String::new() } else { format!("lavfi=[{}]", f.join(",")) }
}
