//! Ses dosyaları: etiketler, kapak, şarkı sözü, dalga biçimi ve tayf.
use crate::dil::tr;
use crate::trf;
use crate::guvenli::Temp;
use crate::util::{ext_of, fmt_num, write_atomic};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag, TagType};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;

/// Düzenlenebilen alanlar. Sıra, `Song::v` ve düzenleyicideki alanlarla aynıdır.
pub const FIELDS: [&str; 10] = ["Şarkı", "Sanatçı", "Albüm", "Albüm sanatçısı", "Yıl", "Tür", "Parça no", "Disk no", "Besteci", "Yorum"];
pub const TITLE: usize = 0;
pub const ARTIST: usize = 1;
pub const ALBUM: usize = 2;
pub const ALBUM_ARTIST: usize = 3;
pub const YEAR: usize = 4;
pub const TRACK: usize = 6;
pub const DISC: usize = 7;

#[derive(Clone, Default, Debug)]
pub struct Song {
    pub v: [String; 10],
    pub lyrics: Vec<Line>,
    pub cover: bool,
    pub dur: f64,
    pub facts: Vec<(String, String)>,
    /// Etiketleri yazılabilen bir tür mü?
    pub editable: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub t: Option<f64>,
    pub s: String,
}
/// Yapılacak değişiklikler; `None` olanlara dokunulmaz.
#[derive(Default)]
pub struct Edit {
    pub v: Option<[String; 10]>,
    /// Boş liste kapağı kaldırır.
    pub cover: Option<Vec<u8>>,
    /// Boş metin sözleri kaldırır.
    pub lyrics: Option<String>,
    /// Ses düzeyi (kazanç dB, tepe 0–1).
    pub gain: Option<(f64, f64)>,
}

fn open(p: &Path) -> Res<TaggedFile> {
    let bad = |_| tr("Bu ses türünün etiketleri okunamıyor", "The tags of this audio type can't be read").to_string();
    let f = std::fs::File::open(p).map_err(|e| trf!("Dosya açılamadı: {e}", "The file couldn't be opened: {e}"))?;
    let mut pr = Probe::new(std::io::BufReader::new(f)).options(ParseOptions::new());
    // Tür önce içerikten, olmazsa uzantıdan anlaşılır: yanlış adlandırılmış dosyalar da çalışır.
    pr = pr.guess_file_type().map_err(|e| e.to_string())?;
    if pr.file_type().is_none() {
        let t = FileType::from_ext(ext_of(p)).ok_or(tr("Bu ses türünün etiketleri düzenlenemiyor", "The tags of this audio type can't be edited"))?;
        pr = pr.set_file_type(t);
    }
    pr.read().map_err(bad)
}
fn first<'a>(f: &'a TaggedFile, k: &[ItemKey]) -> &'a str {
    let main = f.primary_tag_type();
    f.tag(main).into_iter().chain(f.tags().iter().filter(|t| t.tag_type() != main)).flat_map(|t| k.iter().filter_map(|k| t.get_string(*k))).map(str::trim).find(|s| !s.is_empty()).unwrap_or("")
}
fn of_total(f: &TaggedFile, n: ItemKey, total: ItemKey) -> String {
    let (a, b) = (first(f, &[n]), first(f, &[total]));
    if b.is_empty() || a.is_empty() || a.contains('/') { a.into() } else { format!("{a}/{b}") }
}
fn values(f: &TaggedFile) -> [String; 10] {
    let g = |k: &[ItemKey]| first(f, k).to_string();
    let y = first(f, &[ItemKey::RecordingDate, ItemKey::Year, ItemKey::ReleaseDate]);
    [
        g(&[ItemKey::TrackTitle]),
        g(&[ItemKey::TrackArtist]),
        g(&[ItemKey::AlbumTitle]),
        g(&[ItemKey::AlbumArtist]),
        y.to_string(),
        g(&[ItemKey::Genre]),
        of_total(f, ItemKey::TrackNumber, ItemKey::TrackTotal),
        of_total(f, ItemKey::DiscNumber, ItemKey::DiscTotal),
        g(&[ItemKey::Composer]),
        g(&[ItemKey::Comment]),
    ]
}
fn best_picture(f: &TaggedFile) -> Option<&Picture> {
    let all = || f.tags().iter().flat_map(|t| t.pictures());
    all().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| all().next())
}
pub fn read(p: &Path) -> Res<Song> {
    let f = open(p)?;
    let pr = f.properties();
    let mut facts = vec![];
    if let Some(r) = pr.audio_bitrate().or(pr.overall_bitrate()).filter(|r| *r > 0) {
        facts.push((tr("Bit hızı", "Bitrate").into(), format!("{r} kb/sn")));
    }
    if let Some(h) = pr.sample_rate() {
        facts.push((tr("Örnekleme", "Sample rate").into(), format!("{} kHz", fmt_num(h as f64 / 1000.0, if h % 1000 == 0 { 0 } else { 1 }))));
    }
    if let Some(b) = pr.bit_depth().filter(|b| *b > 1) {
        facts.push((tr("Bit derinliği", "Bit depth").into(), format!("{b} bit")));
    }
    let rg = first(&f, &[ItemKey::ReplayGainTrackGain]);
    if !rg.is_empty() {
        facts.push((tr("Kayıtlı ses düzeyi", "Stored loudness").into(), if crate::dil::en() { rg.to_string() } else { rg.replace('.', ",") }));
    }
    let tags: Vec<&str> = f.tags().iter().map(|t| tag_name(t.tag_type())).collect();
    facts.push((tr("Etiket biçimi", "Tag format").into(), if tags.is_empty() { tr("Yok", "None").into() } else { tags.join(", ") }));
    let side = p.with_extension("lrc");
    let lrc = std::fs::read(&side).ok().map(|b| crate::playlist::decode_text(&b));
    let raw = lrc.unwrap_or_else(|| first(&f, &[ItemKey::Lyrics, ItemKey::UnsyncLyrics]).to_string());
    Ok(Song { v: values(&f), lyrics: lyrics(&raw), cover: best_picture(&f).is_some(), dur: pr.duration().as_secs_f64(), facts, editable: true })
}
fn tag_name(t: TagType) -> &'static str {
    match t {
        TagType::Id3v1 => "ID3v1",
        TagType::Id3v2 => "ID3v2",
        TagType::Ape => "APE",
        TagType::Mp4Ilst => "MP4",
        TagType::VorbisComments => "Vorbis",
        TagType::RiffInfo => "RIFF",
        TagType::AiffText => "AIFF",
        _ => tr("Diğer", "Other"),
    }
}
/// Dosyaya gömülü kapağın özgün baytları; yoksa klasördeki kapak görseli.
pub fn cover(p: &Path) -> Option<Vec<u8>> {
    if let Some(d) = open(p).ok().and_then(|f| best_picture(&f).map(|p| p.data().to_vec())) {
        return Some(d);
    }
    let dir = p.parent()?;
    ["cover", "folder", "front", "kapak", "albumart"].iter().flat_map(|n| ["jpg", "jpeg", "png", "webp"].iter().map(move |e| dir.join(format!("{n}.{e}")))).find(|f| f.is_file()).and_then(|f| std::fs::read(f).ok())
}

fn put(t: &mut Tag, k: ItemKey, s: &str) {
    t.remove_key(k);
    if !s.is_empty() {
        t.insert_text(k, s.to_string());
    }
}
fn apply(t: &mut Tag, old: &[String; 10], e: &Edit) {
    if let Some(v) = &e.v {
        let num = |t: &mut Tag, n: ItemKey, total: ItemKey, s: &str| {
            let (a, b) = s.split_once('/').unwrap_or((s, ""));
            put(t, n, a.trim());
            put(t, total, b.trim());
        };
        for (i, s) in v.iter().enumerate() {
            let s = s.trim();
            // Değişmeyen alan hiç yazılmaz: çoklu sanatçı gibi özel değerler bozulmaz.
            if s == old[i] {
                continue;
            }
            match i {
                TITLE => put(t, ItemKey::TrackTitle, s),
                ARTIST => put(t, ItemKey::TrackArtist, s),
                ALBUM => put(t, ItemKey::AlbumTitle, s),
                ALBUM_ARTIST => put(t, ItemKey::AlbumArtist, s),
                YEAR => {
                    put(t, ItemKey::Year, "");
                    put(t, ItemKey::RecordingDate, s);
                    if !s.is_empty() && t.get_string(ItemKey::RecordingDate).is_none() {
                        put(t, ItemKey::Year, s);
                    }
                }
                5 => put(t, ItemKey::Genre, s),
                TRACK => num(t, ItemKey::TrackNumber, ItemKey::TrackTotal, s),
                DISC => num(t, ItemKey::DiscNumber, ItemKey::DiscTotal, s),
                8 => put(t, ItemKey::Composer, s),
                _ => put(t, ItemKey::Comment, s),
            }
        }
    }
    if let Some(s) = &e.lyrics {
        t.remove_key(ItemKey::Lyrics);
        t.remove_key(ItemKey::UnsyncLyrics);
        if !s.trim().is_empty() && !t.insert_text(ItemKey::Lyrics, s.clone()) {
            t.insert_text(ItemKey::UnsyncLyrics, s.clone());
        }
    }
    if let Some((g, p)) = e.gain {
        put(t, ItemKey::ReplayGainTrackGain, &format!("{g:.2} dB"));
        put(t, ItemKey::ReplayGainTrackPeak, &format!("{p:.6}"));
    }
}
fn picture(d: &[u8]) -> Option<Picture> {
    let m = if d.starts_with(&[0xFF, 0xD8]) { MimeType::Jpeg } else if d.starts_with(b"\x89PNG") { MimeType::Png } else { return None };
    Some(Picture::unchecked(d.to_vec()).pic_type(PictureType::CoverFront).mime_type(m).build())
}
/// Değişiklikleri kopyaya yazar, kopyayı yeniden okuyup doğrular, ancak ondan sonra asıl dosyanın yerine koyar.
pub fn edit(p: &Path, e: &Edit) -> Res<()> {
    let mut f = open(p)?;
    let (old, dur) = (values(&f), f.properties().duration().as_secs_f64());
    let main = f.primary_tag_type();
    if f.tag(main).is_none() {
        // Yalnız eski biçimde etiketi olan dosyada bilgiler yeni biçime taşınır.
        let mut t = f.first_tag().cloned().unwrap_or_else(|| Tag::new(main));
        if t.tag_type() != main {
            t.re_map(main);
        }
        f.insert_tag(t);
    }
    let pic = match &e.cover {
        Some(d) if !d.is_empty() => Some(picture(d).ok_or(tr("Kapak JPEG ya da PNG olmalı", "The cover must be a JPEG or PNG"))?),
        _ => None,
    };
    let types: Vec<TagType> = f.tags().iter().map(|t| t.tag_type()).collect();
    for ty in types {
        let Some(t) = f.tag_mut(ty) else { continue };
        apply(t, &old, e);
        if e.cover.is_some() {
            while t.picture_count() > 0 {
                t.remove_picture(0);
            }
            if let (true, Some(p)) = (ty == main, &pic) {
                t.push_picture(p.clone());
            }
        }
    }
    let temp = Temp::beside(p);
    let tmp = temp.0.clone();
    (|| {
        std::fs::copy(p, &tmp).map_err(|e| trf!("Bu klasöre yazılamıyor: {e}", "Can't write to this folder: {e}"))?;
        if let Ok(m) = std::fs::metadata(&tmp) {
            let mut q = m.permissions();
            if q.readonly() {
                return Err(tr("Dosya salt okunur. Önce Dosya Gezgini'nden bu özelliği kaldırın.", "The file is read-only. Remove this attribute in File Explorer first.").to_string());
            }
            #[allow(clippy::permissions_set_readonly_false)]
            q.set_readonly(false);
        }
        f.save_to_path(&tmp, WriteOptions::default()).map_err(|e| trf!("Etiketler yazılamadı: {e}", "The tags couldn't be written: {e}"))?;
        // Doğrulama: ses aynı uzunlukta olmalı, yazılan alanlar geri okunabilmeli.
        let n = open(&tmp)?;
        if (n.properties().duration().as_secs_f64() - dur).abs() > 0.1 {
            return Err(tr("Doğrulama başarısız oldu, dosya değiştirilmedi", "Verification failed; the file wasn't changed").into());
        }
        if let Some(v) = &e.v {
            let got = values(&n);
            for i in [TITLE, ARTIST, ALBUM] {
                if got[i] != v[i].trim() {
                    return Err(trf!("\"{}\" alanı bu dosyaya yazılamadı, dosya değiştirilmedi", "The \"{}\" field couldn't be written to this file; the file wasn't changed", crate::dil::late(FIELDS[i])));
                }
            }
        }
        if pic.is_some() && best_picture(&n).is_none() {
            return Err(tr("Bu ses türüne kapak eklenemiyor, dosya değiştirilmedi", "Covers can't be added to this audio type; the file wasn't changed").into());
        }
        Ok(())
    })()?;
    crate::guvenli::swap(temp, p).map_err(|e| match e.raw_os_error() {
        Some(5 | 32 | 33 | 1175) => tr("Dosya başka bir program tarafından kullanılıyor, değiştirilmedi", "Another program is using the file; it wasn't changed").into(),
        _ => trf!("Etiketler yazılamadı: {e}", "The tags couldn't be written: {e}"),
    })
}
/// Dönüştürülen ya da kesilen dosyaya kaynağın bilgilerini, kapağını ve sözlerini taşır.
pub fn copy_tags(src: &Path, dst: &Path, range: Option<(f64, f64)>) -> Res<()> {
    let s = read(src)?;
    let words = shift(&s.lyrics, range);
    let mut e = Edit { v: Some(s.v), cover: cover(src).and_then(|c| fit_cover(&c).ok()), lyrics: (!words.is_empty()).then(|| to_lrc(&words)), gain: None };
    edit(dst, &e).or_else(|_| {
        e.cover = None; // kapak kabul etmeyen türlerde (WavPack gibi) diğer bilgiler yine taşınır
        edit(dst, &e)
    })
}
/// Kesilen aralığa düşen satırlar, yeni başlangıca göre kaydırılmış zamanlarla.
fn shift(v: &[Line], range: Option<(f64, f64)>) -> Vec<Line> {
    let Some((a, b)) = range.filter(|_| v.first().is_some_and(|l| l.t.is_some())) else { return v.to_vec() };
    let at = |l: &Line| l.t.unwrap_or(0.0);
    let from = v.iter().rposition(|l| at(l) <= a).unwrap_or(0);
    v[from..].iter().filter(|l| at(l) < b).map(|l| Line { t: Some((at(l) - a).max(0.0)), s: l.s.clone() }).collect()
}
/// Seçilen görseli kapak olarak uygun hâle getirir: büyükse küçültür, gerekirse JPEG yapar.
pub fn fit_cover(b: &[u8]) -> Res<Vec<u8>> {
    if b.len() < 1_500_000 && picture(b).is_some() {
        return Ok(b.to_vec());
    }
    let p = crate::decode::from_memory(b, 1200)?;
    crate::export::encode(&p, crate::export::Fmt::Jpeg, 0.9)
}

// ---------------------------------------------------------------- şarkı sözleri
fn stamp(s: &str) -> Option<f64> {
    let (m, r) = s.split_once(':')?;
    let (m, r): (f64, f64) = (m.trim().parse().ok()?, r.trim().replace(':', ".").parse().ok()?);
    (m >= 0.0 && r >= 0.0).then_some(m * 60.0 + r)
}
/// LRC (zamanlı) ya da düz metin. Zamanlı satırlar sıralı döner.
pub fn lyrics(s: &str) -> Vec<Line> {
    let (mut timed, mut plain, mut off) = (vec![], vec![], 0.0);
    for l in s.lines() {
        let mut l = l.trim();
        let mut at = vec![];
        let mut meta = false;
        while let Some((tag, rest)) = l.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = stamp(tag) {
                at.push(t);
            } else if let Some((k, v)) = tag.split_once(':').filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic() || c == '#')) {
                if k.eq_ignore_ascii_case("offset") {
                    off = v.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
                }
                meta = true;
            } else {
                break;
            }
            l = rest.trim_start();
        }
        if at.is_empty() {
            if !meta {
                plain.push(Line { t: None, s: l.into() });
            }
            continue;
        }
        // Sözcük düzeyindeki <dk:sn> imleri gösterilmez.
        let mut t = String::new();
        let mut r = l;
        while let Some((a, b)) = r.split_once('<') {
            t += a;
            match b.split_once('>').filter(|(x, _)| stamp(x).is_some()) {
                Some((_, z)) => r = z,
                None => {
                    t.push('<');
                    r = b;
                }
            }
        }
        t += r;
        timed.extend(at.into_iter().map(|q| Line { t: Some(q), s: t.trim().into() }));
    }
    if timed.is_empty() {
        while plain.last().is_some_and(|l: &Line| l.s.is_empty()) {
            plain.pop();
        }
        return plain;
    }
    timed.iter_mut().for_each(|l| l.t = l.t.map(|t| (t - off).max(0.0)));
    timed.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    timed
}
pub fn to_lrc(v: &[Line]) -> String {
    v.iter().map(|l| match l.t { Some(t) => format!("[{:02}:{:05.2}]{}\r\n", (t / 60.0) as u32, t % 60.0, l.s), None => format!("{}\r\n", l.s) }).collect()
}
/// "03 - Sanatçı - Şarkı" gibi dosya adlarından alanları çıkarır.
pub fn from_name(stem: &str) -> (String, String, String) {
    let s = stem.replace('_', " ");
    let mut v: Vec<&str> = s.split(" - ").map(str::trim).filter(|x| !x.is_empty()).collect();
    let mut no = String::new();
    if let Some(f) = v.first().copied() {
        let d: String = f.chars().take_while(|c| c.is_ascii_digit()).collect();
        let rest = f[d.len()..].trim_start_matches(['.', ')', '-', ' ']);
        let marked = d.starts_with('0') || f[d.len()..].trim_start().starts_with(['.', ')', '-']);
        if (1..=3).contains(&d.len()) && (rest.is_empty() && v.len() > 1 || !rest.is_empty() && marked) {
            no = d.trim_start_matches('0').to_string();
            if rest.is_empty() {
                v.remove(0);
            } else {
                v[0] = rest;
            }
        }
    }
    match v.len() {
        0 => (no, String::new(), s.trim().into()),
        1 => (no, String::new(), v[0].into()),
        _ => (no, v[0].into(), v[1..].join(" - ")),
    }
}

// ---------------------------------------------------------------- dalga biçimi ve tayf
pub const BINS: usize = 400;
pub const BANDS: usize = 40;
const HZ: u32 = 16_000;
pub struct Wave {
    pub peaks: Vec<f32>,
    pcm: Vec<i16>,
}
/// Dosyayı düşük çözünürlükte çözer. Uzun kayıtlarda yalnız dalga biçimi tutulur, bellek dolmaz.
pub fn wave(p: &Path, dur: f64) -> Res<Wave> {
    if dur > 4.0 * 3600.0 {
        return Err(tr("Çok uzun", "Too long").into());
    }
    let long = dur > 1800.0;
    let tmp = std::env::temp_dir().join(format!("better-{}-{:x}.raw", std::process::id(), crate::loader::hash(&p.to_string_lossy().to_string())));
    let r = crate::mpv::pcm(p, &tmp, if long { 2000 } else { HZ }).and_then(|_| std::fs::read(&tmp).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&tmp);
    let pcm: Vec<i16> = r?.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    if pcm.is_empty() {
        return Err(tr("Ses yok", "No audio").into());
    }
    let n = pcm.len();
    let mut peaks: Vec<f32> = (0..BINS)
        .map(|i| {
            let s = &pcm[i * n / BINS..((i + 1) * n / BINS).max(i * n / BINS + 1).min(n)];
            // Tepe ile ortalama gücün karışımı kulağın duyduğuna daha yakın görünür.
            let pk = s.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0) as f32;
            let rms = (s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / s.len().max(1) as f64).sqrt() as f32;
            (pk * 0.45 + rms * 1.1) / 32768.0
        })
        .collect();
    let top = peaks.iter().copied().fold(0.02, f32::max);
    peaks.iter_mut().for_each(|v| *v /= top);
    Ok(Wave { peaks, pcm: if long { vec![] } else { pcm } })
}
impl Wave {
    /// `t` anındaki tayf: alçaktan yükseğe, 0–1.
    pub fn bands(&self, t: f64) -> [f32; BANDS] {
        const N: usize = 2048;
        let mut out = [0.0; BANDS];
        let c = (t * HZ as f64) as usize;
        if c + N / 2 >= self.pcm.len() {
            return out;
        }
        let a = c.saturating_sub(N / 2);
        let mut re: Vec<f32> = (0..N).map(|i| self.pcm[a + i] as f32 / 32768.0 * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())).collect();
        let mut im = vec![0.0f32; N];
        fft(&mut re, &mut im);
        let hz = HZ as f32 / N as f32;
        let edge = |i: usize| 45.0 * (7600.0f32 / 45.0).powf(i as f32 / BANDS as f32);
        for (i, o) in out.iter_mut().enumerate() {
            let (lo, hi) = ((edge(i) / hz) as usize, (edge(i + 1) / hz).ceil() as usize);
            let m = (lo.max(1)..hi.max(lo + 1).min(N / 2)).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0.0, f32::max) / (N as f32 / 4.0);
            // Yüksek sesler doğal olarak zayıftır, sekizde bir başına biraz yükseltilir.
            let db = 20.0 * m.max(1e-6).log10() + 4.0 * i as f32 / BANDS as f32 * 4.0;
            *o = ((db + 62.0) / 56.0).clamp(0.0, 1.0);
        }
        out
    }
}
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1;
        while j & b != 0 {
            j ^= b;
            b >>= 1;
        }
        j |= b;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut l = 2;
    while l <= n {
        let w = -std::f32::consts::TAU / l as f32;
        for k in 0..l / 2 {
            let (s, c) = (w * k as f32).sin_cos();
            for i in (k..n).step_by(l) {
                let q = i + l / 2;
                let (x, y) = (re[q] * c - im[q] * s, re[q] * s + im[q] * c);
                (re[q], im[q]) = (re[i] - x, im[i] - y);
                re[i] += x;
                im[i] += y;
            }
        }
        l *= 2;
    }
}

// ---------------------------------------------------------------- müzik kitaplığı
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Brief {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub by: String,
    pub no: u32,
    pub disc: u32,
    pub dur: f64,
}
impl Brief {
    pub fn of(s: &Song) -> Brief {
        let v = &s.v;
        let n = |s: &str| s.split('/').next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
        let by = if v[ALBUM_ARTIST].is_empty() { v[ARTIST].clone() } else { v[ALBUM_ARTIST].clone() };
        Brief { no: n(&v[TRACK]), disc: n(&v[DISC]), title: v[TITLE].clone(), artist: v[ARTIST].clone(), album: v[ALBUM].clone(), by, dur: s.dur }
    }
}
pub fn brief(p: &Path) -> Option<Brief> {
    let f = open(p).ok()?;
    Some(Brief::of(&Song { v: values(&f), dur: f.properties().duration().as_secs_f64(), ..Default::default() }))
}
/// Müzik dosyalarının özetini çıkarır; değişmeyen dosyalar önbellekten gelir.
pub fn index(items: &[(PathBuf, u64, u64)], cache: &Path) -> HashMap<PathBuf, Brief> {
    let mut old: HashMap<String, Brief> = HashMap::new();
    for l in std::fs::read_to_string(cache).unwrap_or_default().lines() {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() == 8 {
            let s = |i: usize| c[i].to_string();
            let n = |i: usize| c[i].parse().unwrap_or(0);
            old.insert(s(0), Brief { title: s(1), artist: s(2), album: s(3), by: s(4), no: n(5), disc: n(6), dur: c[7].parse().unwrap_or(0.0) });
        }
    }
    let (mut out, mut text, mut fresh) = (HashMap::new(), String::new(), old.len() != items.len());
    for (p, size, time) in items {
        let key = format!("{}|{size}|{time}", p.display());
        let b = old.remove(&key).unwrap_or_else(|| {
            fresh = true;
            brief(p).unwrap_or_default()
        });
        let c = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        text += &format!("{key}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\n", c(&b.title), c(&b.artist), c(&b.album), c(&b.by), b.no, b.disc, b.dur);
        out.insert(p.clone(), b);
    }
    if fresh {
        let _ = cache.parent().map(std::fs::create_dir_all);
        let _ = write_atomic(cache, text.as_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wav(p: &Path) {
        let pcm: Vec<u8> = (0..16000).flat_map(|i| (((i as f32 * 0.2).sin() * 9000.0) as i16).to_le_bytes()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + pcm.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        b.extend(16000u32.to_le_bytes());
        b.extend(32000u32.to_le_bytes());
        b.extend(b"\x02\0\x10\0data");
        b.extend((pcm.len() as u32).to_le_bytes());
        b.extend(pcm);
        std::fs::write(p, b).unwrap();
    }
    #[test]
    fn tags_roundtrip() {
        let d = std::env::temp_dir().join(format!("better-ses-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.wav");
        wav(&p);
        assert_eq!(read(&p).unwrap().v[TITLE], "");
        let mut v: [String; 10] = Default::default();
        for (i, s) in ["Şarkı İ", "Sanatçı", "Albüm", "", "2024", "Pop", "3/12", "1", "", "not"].iter().enumerate() {
            v[i] = s.to_string();
        }
        let png = {
            let px = crate::decode::Pix { w: 2, h: 2, data: vec![255; 16], opaque: true };
            crate::export::encode(&px, crate::export::Fmt::Png, 1.0).unwrap()
        };
        edit(&p, &Edit { v: Some(v.clone()), cover: Some(png.clone()), lyrics: Some("[00:01.00]bir\n[00:02.50]iki".into()), gain: Some((-3.5, 0.9)) }).unwrap();
        let s = read(&p).unwrap();
        assert_eq!(s.v, v);
        assert!(s.cover && (s.dur - 1.0).abs() < 0.02);
        assert_eq!(s.lyrics[1], Line { t: Some(2.5), s: "iki".into() });
        assert_eq!(cover(&p).unwrap(), png);
        edit(&p, &Edit { cover: Some(vec![]), lyrics: Some(String::new()), ..Default::default() }).unwrap();
        let s = read(&p).unwrap();
        assert!(!s.cover && s.lyrics.is_empty() && s.v == v);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1); // geçici dosya kalmaz
        // önbellek
        let c = d.join("m.tsv");
        let it = [(p.clone(), 1, 2)];
        let a = index(&it, &c);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(index(&it, &c)[&p], a[&p]);
        assert_eq!((a[&p].no, a[&p].album.as_str()), (3, "Albüm"));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn lrc() {
        let v = lyrics("[ar:Biri]\n[offset:500]\n[00:10.00][00:20.5]Nakarat\n[00:12.00]<00:12.10>iki <00:12.50>sözcük a < b\n");
        assert_eq!(v.iter().map(|l| (l.t.unwrap(), l.s.as_str())).collect::<Vec<_>>(), [(9.5, "Nakarat"), (11.5, "iki sözcük a < b"), (20.0, "Nakarat")]);
        assert_eq!(lyrics("düz\n[Nakarat]\n\n").len(), 2);
        assert_eq!(lyrics(&to_lrc(&v)), v);
        let k = shift(&v, Some((10.0, 19.0)));
        assert_eq!(k.iter().map(|l| (l.t.unwrap(), l.s.as_str())).collect::<Vec<_>>(), [(0.0, "Nakarat"), (1.5, "iki sözcük a < b")]);
    }
    #[test]
    fn names() {
        let f = |s: &str| from_name(s);
        let t = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(f("03 - Barış Manço - Gülpembe"), t("3", "Barış Manço", "Gülpembe"));
        assert_eq!(f("07. Gülpembe"), t("7", "", "Gülpembe"));
        assert_eq!(f("99 Luftballons"), t("", "", "99 Luftballons")); // sayı şarkının adından olabilir
        assert_eq!(f("05 Gülpembe"), t("5", "", "Gülpembe"));
        assert_eq!(f("Nena - 99 Luftballons"), t("", "Nena", "99 Luftballons"));
    }
    #[test]
    fn spectrum_peak() {
        let pcm: Vec<i16> = (0..32000).map(|i| ((i as f32 * std::f32::consts::TAU * 1000.0 / HZ as f32).sin() * 20000.0) as i16).collect();
        let b = Wave { peaks: vec![], pcm }.bands(1.0);
        let top = b.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let hz = 45.0 * (7600.0f32 / 45.0).powf((top as f32 + 0.5) / BANDS as f32);
        assert!((850.0..1200.0).contains(&hz), "{hz}");
    }
}
