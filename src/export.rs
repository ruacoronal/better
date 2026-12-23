//! Kaydetme, dönüştürme ve biçime özel kayıpsız işlemler.
use crate::dil::tr;
use crate::trf;
use crate::decode::{orient, shrink, wic, Pix, Res};
use crate::util::par_rows;
use std::path::{Path, PathBuf};
use windows::core::{GUID, PWSTR};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::*;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Adjust {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temp: f32,
    /// Yeşil–macenta dengesi.
    pub tint: f32,
    pub shadows: f32,
    pub lights: f32,
    pub sharp: f32,
    pub noise: f32,
}
/// Sıcaklık ve tonun en uçta kanallara etkisi.
pub const K_TEMP: f32 = 0.3;
pub const K_TINT: f32 = 0.25;
impl Adjust {
    /// Matrisle anlatılamayan bir ton ayarı yok.
    pub fn flat_tone(&self) -> bool {
        self.shadows == 0.0 && self.lights == 0.0
    }
    pub fn flat(&self) -> bool {
        self.flat_tone() && self.sharp == 0.0 && self.noise == 0.0
    }
    pub fn is_zero(&self) -> bool {
        *self == Adjust::default()
    }
    /// Direct2D ColorMatrix düzeni (5×4). GPU önizlemesi ile dışa aktarma aynı matrisi kullanır.
    pub fn matrix(&self) -> [f32; 20] {
        let e = 2f32.powf(self.exposure / 2.2);
        let c = if self.contrast >= 0.0 { 1.0 + self.contrast * 1.2 } else { 1.0 + self.contrast * 0.7 };
        let off = (1.0 - c) * 0.5;
        let s = 1.0 + self.saturation;
        let (lr, lg, lb) = (0.2126 * (1.0 - s), 0.7152 * (1.0 - s), 0.0722 * (1.0 - s));
        let t = [1.0 + K_TEMP * self.temp, 1.0 - K_TINT * self.tint, 1.0 - K_TEMP * self.temp];
        let sat = [[lr + s, lr, lr], [lg, lg + s, lg], [lb, lb, lb + s]];
        let mut m = [0f32; 20];
        for i in 0..3 {
            for o in 0..3 {
                m[i * 4 + o] = sat[i][o] * t[i] * e * c;
            }
        }
        m[15] = 1.0;
        for o in 0..3 {
            m[16 + o] = off;
        }
        m
    }
}
pub fn apply(p: &mut Pix, m: &[f32; 20]) {
    par_rows(&mut p.data, p.w as usize * 4, |_, r| {
        for c in r.chunks_exact_mut(4) {
            let (b, g, rr, a) = (c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32);
            for (k, o) in [(2usize, 0usize), (1, 1), (0, 2)] {
                c[k] = (rr * m[o] + g * m[4 + o] + b * m[8 + o] + m[16 + o] * a + 0.5).clamp(0.0, a) as u8;
            }
        }
    });
}
/// Görünüm dönüşümü: önce saat yönünde `rot`×90°, sonra yatay/dikey ayna.
pub fn transform(p: Pix, rot: u8, fh: bool, fv: bool) -> Result<Pix, String> {
    let p = orient(p, [1, 6, 3, 8][rot as usize & 3])?;
    let p = if fh { orient(p, 2)? } else { p };
    if fv { orient(p, 4) } else { Ok(p) }
}
pub fn crop(p: &Pix, x: u32, y: u32, w: u32, h: u32) -> Pix {
    let (x, y) = (x.min(p.w - 1), y.min(p.h - 1));
    let (w, h) = (w.clamp(1, p.w - x), h.clamp(1, p.h - y));
    let mut d = Vec::with_capacity(w as usize * h as usize * 4);
    for r in y..y + h {
        let s = (r as usize * p.w as usize + x as usize) * 4;
        d.extend_from_slice(&p.data[s..s + w as usize * 4]);
    }
    Pix { w, h, data: d, opaque: p.opaque }
}
/// Saydam kenarların dışındaki alan.
pub fn trim_box(p: &Pix) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (p.w as usize, p.h as usize);
    let row = |y: usize| p.data[y * w * 4..(y + 1) * w * 4].chunks_exact(4).any(|c| c[3] > 2);
    let y0 = (0..h).find(|y| row(*y))?;
    let y1 = (0..h).rev().find(|y| row(*y))?;
    let col = |x: usize| (y0..=y1).any(|y| p.data[(y * w + x) * 4 + 3] > 2);
    let x0 = (0..w).find(|x| col(*x))?;
    let x1 = (0..w).rev().find(|x| col(*x))?;
    Some((x0 as u32, y0 as u32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Fmt {
    Jpeg,
    Png,
    Webp,
    Heic,
    Tiff,
    Bmp,
}
impl Fmt {
    pub const ALL: [Fmt; 6] = [Fmt::Jpeg, Fmt::Png, Fmt::Webp, Fmt::Heic, Fmt::Tiff, Fmt::Bmp];
    pub fn ext(self) -> &'static str {
        ["jpg", "png", "webp", "heic", "tiff", "bmp"][self as usize]
    }
    pub fn label(self) -> &'static str {
        ["JPEG", "PNG", "WebP", "HEIC", "TIFF", "BMP"][self as usize]
    }
    pub fn lossy(self) -> bool {
        matches!(self, Fmt::Jpeg | Fmt::Heic)
    }
}
fn e2s(e: windows::core::Error) -> String {
    e.message()
}
/// JPEG/BMP saydamlık tutamaz: beyaz zemine oturt.
fn flatten(p: &Pix) -> Vec<u8> {
    let mut d = p.data.clone();
    if !p.opaque {
        par_rows(&mut d, p.w as usize * 4, |_, r| {
            for c in r.chunks_exact_mut(4) {
                let k = 255 - c[3];
                for v in &mut c[..3] {
                    *v = v.saturating_add(k);
                }
                c[3] = 255;
            }
        });
    }
    d
}
pub fn encode(p: &Pix, f: Fmt, q: f32) -> Res<Vec<u8>> {
    encode_with(p, f, q, None)
}
/// Çekim bilgileriyle birlikte kodlar. TIFF, BMP ve HEIC çıktısı bilgi taşımaz.
pub fn encode_with(p: &Pix, f: Fmt, q: f32, exif: Option<&[u8]>) -> Res<Vec<u8>> {
    let Some(x) = exif.filter(|_| f != Fmt::Webp) else { return encode_plain(p, f, q, exif) };
    let mut b = encode_plain(p, f, q, None)?;
    match f {
        Fmt::Jpeg if x.len() < 65_000 => {
            // APP1, JFIF başlığından hemen sonra gelmeli.
            let at = segments(&b)?.0.first().filter(|s| s.0 == 0xE0).map_or(2, |s| s.2);
            let s = [&[0xFF, 0xE1][..], &(x.len() as u16 + 8).to_be_bytes(), b"Exif\0\0", x].concat();
            b.splice(at..at, s);
        }
        Fmt::Png => {
            let body = [b"eXIf", x].concat();
            let mut c = flate2::Crc::new();
            c.update(&body);
            b.splice(33..33, [&(x.len() as u32).to_be_bytes()[..], &body, &c.sum().to_be_bytes()].concat());
        }
        _ => {}
    }
    Ok(b)
}
/// Özgün dosyanın çekim bilgilerini kopyaya uygun biçimde yeniden kurar: yön 1 olur (pikseller zaten çevrildi),
/// ölçü yenilenir; küçük resim, üretici notları ve dosyaya özgü yapı bilgileri taşınmaz.
pub fn carry_exif(src: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let mut r = exif::Reader::new();
    r.continue_on_error(true);
    let e = match r.read_from_container(&mut std::io::BufReader::new(std::fs::File::open(src).ok()?)) {
        Ok(e) => e,
        Err(exif::Error::PartialResult(p)) => p.into_inner().0,
        Err(_) => return None,
    };
    rebuild_exif(&e, w, h)
}
fn rebuild_exif(e: &exif::Exif, w: u32, h: u32) -> Option<Vec<u8>> {
    use exif::{Context, Field, In, Tag, Value};
    let keep = |f: &&Field| {
        let base = [Tag::ImageDescription, Tag::Make, Tag::Model, Tag::XResolution, Tag::YResolution, Tag::ResolutionUnit, Tag::Software, Tag::DateTime, Tag::Artist, Tag::Copyright];
        let skip = [Tag::MakerNote, Tag::PixelXDimension, Tag::PixelYDimension];
        f.ifd_num == In::PRIMARY && match f.tag.context() {
            Context::Tiff => base.contains(&f.tag),
            Context::Exif => !skip.contains(&f.tag),
            Context::Gps => true,
            _ => false,
        } && match &f.value {
            Value::Unknown(..) => false,
            Value::Undefined(v, _) => v.len() < 16_384,
            Value::Ascii(v) => v.iter().map(|x| x.len()).sum::<usize>() < 16_384,
            _ => true,
        }
    };
    let v: Vec<&Field> = e.fields().filter(keep).collect();
    if v.is_empty() {
        return None;
    }
    let own = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
    let own = [own(Tag::Orientation, Value::Short(vec![1])), own(Tag::PixelXDimension, Value::Long(vec![w])), own(Tag::PixelYDimension, Value::Long(vec![h]))];
    let mut o = std::io::Cursor::new(vec![]);
    let mut x = exif::experimental::Writer::new();
    v.into_iter().chain(&own).for_each(|f| x.push_field(f));
    x.write(&mut o, false).ok()?;
    Some(o.into_inner())
}
fn encode_plain(p: &Pix, f: Fmt, q: f32, exif: Option<&[u8]>) -> Res<Vec<u8>> {
    if f == Fmt::Webp {
        let mut v = Vec::with_capacity(p.data.len());
        for c in p.data.chunks_exact(4) {
            let a = c[3] as u32;
            let un = |x: u8| if a == 0 { 0 } else { ((x as u32 * 255 + a / 2) / a).min(255) as u8 };
            v.extend_from_slice(&[un(c[2]), un(c[1]), un(c[0]), c[3]]);
        }
        let mut out = vec![];
        let mut e = image::codecs::webp::WebPEncoder::new_lossless(&mut out);
        if let Some(x) = exif {
            let _ = image::ImageEncoder::set_exif_metadata(&mut e, x.to_vec());
        }
        e.encode(&v, p.w, p.h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
        return Ok(out);
    }
    unsafe {
        let w = wic();
        let st = CreateStreamOnHGlobal(None, true).map_err(e2s)?;
        let id: GUID = match f {
            Fmt::Jpeg => GUID_ContainerFormatJpeg,
            Fmt::Png => GUID_ContainerFormatPng,
            Fmt::Heic => GUID_ContainerFormatHeif,
            Fmt::Tiff => GUID_ContainerFormatTiff,
            _ => GUID_ContainerFormatBmp,
        };
        let en = w.CreateEncoder(&id, std::ptr::null()).map_err(|_| if f == Fmt::Heic { tr("HEIC kaydetmek için Windows'un HEIF/HEVC eklentileri gerekiyor", "Saving as HEIC needs the Windows HEIF/HEVC extensions").to_string() } else { tr("Kodlayıcı bulunamadı", "Encoder not found").into() })?;
        en.Initialize(&st, WICBitmapEncoderNoCache).map_err(e2s)?;
        let (mut fr, mut bag) = (None, None);
        en.CreateNewFrame(&mut fr, &mut bag).map_err(e2s)?;
        let fr = fr.ok_or(tr("Kodlayıcı açılamadı", "The encoder couldn't be opened"))?;
        if let (true, Some(b)) = (f.lossy(), &bag) {
            let mut n: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let pb = PROPBAG2 { pstrName: PWSTR(n.as_mut_ptr()), ..Default::default() };
            let v = windows::core::VARIANT::from(q.clamp(0.05, 1.0));
            let _ = b.Write(1, &pb, &v);
        }
        fr.Initialize(bag.as_ref()).map_err(e2s)?;
        fr.SetSize(p.w, p.h).map_err(e2s)?;
        let keep_a = !p.opaque && matches!(f, Fmt::Png | Fmt::Tiff);
        let (data, sf) = if keep_a { (p.data.clone(), GUID_WICPixelFormat32bppPBGRA) } else { (flatten(p), GUID_WICPixelFormat32bppBGR) };
        let mut pf = if keep_a { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        fr.SetPixelFormat(&mut pf).map_err(e2s)?;
        let bm = w.CreateBitmapFromMemory(p.w, p.h, &sf, p.w * 4, &data).map_err(e2s)?;
        let c = w.CreateFormatConverter().map_err(e2s)?;
        c.Initialize(&bm, &pf, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).map_err(e2s)?;
        fr.WriteSource(&c, std::ptr::null()).map_err(e2s)?;
        fr.Commit().map_err(e2s)?;
        en.Commit().map_err(e2s)?;
        let hg = GetHGlobalFromStream(&st).map_err(e2s)?;
        let mut stat = STATSTG::default();
        st.Stat(&mut stat, STATFLAG_NONAME).map_err(e2s)?;
        let ptr = GlobalLock(hg) as *const u8;
        let v = std::slice::from_raw_parts(ptr, stat.cbSize as usize).to_vec();
        let _ = GlobalUnlock(hg);
        Ok(v)
    }
}
pub fn save(p: &Pix, dst: &Path, f: Fmt, q: f32) -> Res<()> {
    crate::util::write_atomic(dst, &encode(p, f, q)?).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))
}
pub fn save_with(p: &Pix, dst: &crate::guvenli::Out, f: Fmt, q: f32, exif: Option<&[u8]>) -> Res<PathBuf> {
    dst.write(&encode_with(p, f, q, exif)?).map_err(|e| trf!("Kaydedilemedi: {e}", "Couldn't save: {e}"))
}
/// Dosya boyutu hedefin altında kalan en yüksek kaliteyi arar; gerekirse ölçüyü de küçültür.
/// `src`: çekim bilgileri bu dosyadan kopyaya geçer ve boyuta sayılır.
pub fn jpeg_under(p: &Pix, limit: usize, src: Option<&Path>) -> Res<(Vec<u8>, f32, (u32, u32))> {
    let mut cur = Pix { w: p.w, h: p.h, data: p.data.clone(), opaque: p.opaque };
    loop {
        let (mut lo, mut hi) = (0.45f32, 0.97f32);
        let mut best = None;
        let x = src.and_then(|s| carry_exif(s, cur.w, cur.h));
        for _ in 0..6 {
            let q = (lo + hi) / 2.0;
            let v = encode_with(&cur, Fmt::Jpeg, q, x.as_deref())?;
            if v.len() <= limit {
                best = Some((v, q, (cur.w, cur.h)));
                lo = q;
            } else {
                hi = q;
            }
        }
        if let Some(b) = best {
            return Ok(b);
        }
        if cur.w.min(cur.h) < 64 {
            return Err(tr("Bu boyuta küçültülemiyor", "It can't be reduced to this size").into());
        }
        cur = shrink(&cur, cur.w * 4 / 5, cur.h * 4 / 5);
    }
}
/// Çok boyutlu Windows simgesi.
pub fn ico(p: &Pix) -> Res<Vec<u8>> {
    // Kareye tamamla
    let s = p.w.max(p.h);
    let mut sq = vec![0u8; s as usize * s as usize * 4];
    let (ox, oy) = ((s - p.w) as usize / 2, (s - p.h) as usize / 2);
    for y in 0..p.h as usize {
        let d = ((y + oy) * s as usize + ox) * 4;
        sq[d..d + p.w as usize * 4].copy_from_slice(&p.data[y * p.w as usize * 4..(y + 1) * p.w as usize * 4]);
    }
    let sq = Pix { w: s, h: s, data: sq, opaque: false };
    let sizes: Vec<u32> = [16, 24, 32, 48, 64, 128, 256].into_iter().filter(|z| *z <= s.max(16)).collect();
    let png: Vec<Vec<u8>> = sizes.iter().map(|z| encode(&shrink(&sq, *z, *z), Fmt::Png, 1.0)).collect::<Res<_>>()?;
    let mut o = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len();
    for (z, d) in sizes.iter().zip(&png) {
        let b = if *z >= 256 { 0 } else { *z as u8 };
        o.extend_from_slice(&[b, b, 0, 0, 1, 0, 32, 0]);
        o.extend_from_slice(&(d.len() as u32).to_le_bytes());
        o.extend_from_slice(&(at as u32).to_le_bytes());
        at += d.len();
    }
    png.iter().for_each(|d| o.extend_from_slice(d));
    Ok(o)
}

// ---------------------------------------------------------------- kayıpsız işlemler

/// Sıkıştırılmış taramanın bittiği yer: verinin içindeki FF 00 ve yeniden başlatma işaretleri atlanır.
fn scan_end(b: &[u8], mut i: usize) -> usize {
    while i + 1 < b.len() {
        if b[i] == 0xFF && !matches!(b[i + 1], 0 | 0xFF | 0xD0..=0xD7) {
            return i;
        }
        i += 1;
    }
    b.len()
}
/// Yalnızca yön etiketi taşıyan EXIF (TIFF başlığından itibaren).
fn turn_exif(o: u8) -> Vec<u8> {
    exif_seg(o)[10..].to_vec()
}
/// JPEG bölümlerini gezer: (işaret, bölüm başlangıcı, bölüm sonu). SOS'ta durur.
fn segments(b: &[u8]) -> Res<(Vec<(u8, usize, usize)>, usize)> {
    let bad = || tr("JPEG yapısı bozuk", "The JPEG structure is damaged").to_string();
    if !b.starts_with(&[0xFF, 0xD8]) {
        return Err(bad());
    }
    let mut v = vec![];
    let mut i = 2;
    loop {
        if *b.get(i).ok_or_else(bad)? != 0xFF {
            return Err(bad());
        }
        let m = *b.get(i + 1).ok_or_else(bad)?;
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA {
            return Ok((v, i));
        }
        let l = u16::from_be_bytes([*b.get(i + 2).ok_or_else(bad)?, *b.get(i + 3).ok_or_else(bad)?]) as usize;
        let e = i + 2 + l;
        if l < 2 || e > b.len() {
            return Err(bad());
        }
        v.push((m, i, e));
        i = e;
    }
}
fn exif_seg(o: u8) -> Vec<u8> {
    let mut e = vec![0xFF, 0xE1, 0, 34];
    e.extend_from_slice(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
    e.push(o);
    e.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    e
}
/// Yalnızca EXIF yön etiketini değiştirir; pikseller hiç yeniden sıkıştırılmaz.
pub fn jpeg_set_orientation(b: &[u8], o: u8) -> Res<Vec<u8>> {
    let (segs, _) = segments(b)?;
    let mut out = b.to_vec();
    for (m, s, e) in &segs {
        if *m == 0xE1 && b[*s + 4..*e].starts_with(b"Exif\0\0") {
            let t = s + 10;
            let le = b.get(t..t + 2) == Some(b"II");
            let u16_ = |p: usize| b.get(p..p + 2).map(|x| if le { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
            let u32_ = |p: usize| b.get(p..p + 4).map(|x| if le { u32::from_le_bytes([x[0], x[1], x[2], x[3]]) } else { u32::from_be_bytes([x[0], x[1], x[2], x[3]]) } as usize);
            if let Some(ifd) = u32_(t + 4).map(|x| x + t) {
                for i in 0..u16_(ifd).unwrap_or(0) as usize {
                    let at = ifd + 2 + i * 12;
                    if at + 12 > *e {
                        break;
                    }
                    if u16_(at) == Some(0x0112) {
                        let v = if le { (o as u16).to_le_bytes() } else { (o as u16).to_be_bytes() };
                        out[at + 8..at + 10].copy_from_slice(&v);
                        return Ok(out);
                    }
                }
            }
            // EXIF var ama yön etiketi yok: diğer bilgileri kaybetmemek için dokunma.
            return Err(tr("Bu dosyanın EXIF bölümünde yön etiketi yok; döndürülmüş kopyayı dışa aktarabilirsiniz", "This file's EXIF section has no orientation tag; you can export a rotated copy").into());
        }
    }
    // JFIF (APP0) varsa ondan hemen sonra ekle.
    let at = segs.first().filter(|s| s.0 == 0xE0).map_or(2, |s| s.2);
    out.splice(at..at, exif_seg(o));
    Ok(out)
}
/// Mevcut yönün üstüne saat yönünde rot×90° ve aynalama ekler.
pub fn compose_orientation(cur: u8, rot: u8, fh: bool, fv: bool) -> u8 {
    // Yönleri 2×2 matrisle temsil et: görüntü = M · kaynak
    const M: [[i8; 4]; 8] = [[1, 0, 0, 1], [-1, 0, 0, 1], [-1, 0, 0, -1], [1, 0, 0, -1], [0, 1, 1, 0], [0, -1, 1, 0], [0, -1, -1, 0], [0, 1, -1, 0]];
    let mul = |a: [i8; 4], b: [i8; 4]| [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3]];
    let mut m = M[(cur.clamp(1, 8) - 1) as usize];
    m = mul(M[[0usize, 5, 2, 7][rot as usize & 3]], m);
    if fh {
        m = mul(M[1], m);
    }
    if fv {
        m = mul(M[3], m);
    }
    M.iter().position(|x| *x == m).map_or(1, |i| i as u8 + 1)
}
/// Konum, kamera, düzenleme geçmişi gibi kişisel bilgileri siler. Pikseller aynen kalır.
pub fn strip_metadata(b: &[u8]) -> Res<Vec<u8>> {
    // Temizlenen görüntü yan yatmasın diye yalnızca yön bilgisi yeniden yazılır.
    let turn = |b: &[u8]| crate::decode::read_exif(b).map_or(1, |e| crate::decode::exif_orient(&e));
    if b.starts_with(&[0xFF, 0xD8]) {
        let o = turn(b);
        let (segs, sos) = segments(b)?;
        let mut out = b[..2].to_vec();
        if o > 1 {
            out.extend(exif_seg(o));
        }
        let keep = |m: u8, d: &[u8]| match m {
            0xE0 => !d.starts_with(b"JFXX"), // ikinci küçük resim
            0xE2 => d.starts_with(b"ICC_PROFILE"),
            0xE1 | 0xE3..=0xED | 0xEF | 0xFE => false,
            _ => true,
        };
        for (m, s, e) in segs {
            if keep(m, &b[s + 4..e]) {
                out.extend_from_slice(&b[s..e]);
            }
        }
        // Aşamalı dosyalarda birden çok tarama vardır. Görüntü bitince durulur: arkasına eklenen ikinci görüntü,
        // video ya da telefonun kendi kaydı konum taşıyabilir.
        let mut i = sos;
        while i + 1 < b.len() {
            let m = b[i + 1];
            if m == 0xFF {
                i += 1;
                continue;
            }
            if m == 0xD9 {
                out.extend([0xFF, 0xD9]);
                break;
            }
            let e = b.get(i + 2..i + 4).map(|l| i + 2 + u16::from_be_bytes([l[0], l[1]]) as usize).filter(|e| *e >= i + 4 && *e <= b.len()).ok_or(tr("JPEG yapısı bozuk", "The JPEG structure is damaged"))?;
            let n = if m == 0xDA { scan_end(b, e) } else { e };
            if keep(m, &b[i + 4..e]) {
                out.extend_from_slice(&b[i..n]);
            }
            i = if m == 0xDA { n } else { scan_end(b, n) };
        }
        return Ok(out);
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let o = turn(b);
        let mut out = b[..8].to_vec();
        let mut i = 8;
        while i + 12 <= b.len() {
            let l = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            let e = i.checked_add(12 + l).filter(|e| *e <= b.len()).ok_or(tr("PNG yapısı bozuk", "The PNG structure is damaged"))?;
            let id = &b[i + 4..i + 8];
            // Zorunlu parçalar ile görünümü etkileyenler kalır; tanınmayan her ek bilgi gider.
            if id[0].is_ascii_uppercase() || matches!(id, b"tRNS" | b"cHRM" | b"gAMA" | b"iCCP" | b"sBIT" | b"sRGB" | b"cICP" | b"mDCV" | b"cLLI" | b"bKGD" | b"hIST" | b"pHYs" | b"sPLT" | b"acTL" | b"fcTL" | b"fdAT") {
                out.extend_from_slice(&b[i..e]);
            }
            if id == b"IHDR" && o > 1 {
                let d = [&b"eXIf"[..], &turn_exif(o)].concat();
                let mut c = flate2::Crc::new();
                c.update(&d);
                out.extend((d.len() as u32 - 4).to_be_bytes());
                out.extend(&d);
                out.extend(c.sum().to_be_bytes());
            }
            if id == b"IEND" {
                break; // arkasına eklenen veri alınmaz
            }
            i = e;
        }
        return Ok(out);
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        let o = turn(b);
        // Dosyanın kendi söylediği boydan sonrası eklentidir.
        let b = &b[..b.len().min(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize + 8)];
        let (mut out, mut wide) = (b[..12].to_vec(), false);
        let mut i = 12;
        while i + 8 <= b.len() {
            let l = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
            let e = i.checked_add(8 + l + (l & 1)).filter(|e| *e <= b.len()).ok_or(tr("WebP yapısı bozuk", "The WebP structure is damaged"))?;
            let id = &b[i..i + 4];
            if matches!(id, b"VP8X" | b"VP8 " | b"VP8L" | b"ALPH" | b"ANIM" | b"ANMF" | b"ICCP") {
                let at = out.len();
                out.extend_from_slice(&b[i..e]);
                if id == b"VP8X" {
                    wide = true;
                    out[at + 8] &= !0x0C; // EXIF ve XMP bayrakları
                    out[at + 8] |= if o > 1 { 8 } else { 0 };
                }
            }
            i = e;
        }
        if wide && o > 1 {
            let d = turn_exif(o);
            out.extend(b"EXIF");
            out.extend((d.len() as u32).to_le_bytes());
            out.extend(&d);
        }
        let n = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&n.to_le_bytes());
        return Ok(out);
    }
    Err(tr("Bu biçimde bilgi temizleme desteklenmiyor", "Removing info isn't supported for this format").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Çekim bilgileri üç biçimde de kopyaya geçer; yön ve ölçü yenilenir, yapı bilgileri geçmez.
    #[test]
    fn exif_travels_with_the_copy() {
        use exif::{Field, In, Rational, Tag, Value};
        let fl = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        let v = [
            fl(Tag::Model, Value::Ascii(vec![b"Deneme 5".to_vec()])),
            fl(Tag::Orientation, Value::Short(vec![6])),
            fl(Tag::FNumber, Value::Rational(vec![Rational { num: 28, denom: 10 }])),
            fl(Tag::MakerNote, Value::Undefined(vec![1; 100], 0)),
            fl(Tag::PixelXDimension, Value::Long(vec![9999])),
            fl(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
        ];
        let mut w = exif::experimental::Writer::new();
        v.iter().for_each(|f| w.push_field(f));
        let mut o = std::io::Cursor::new(vec![]);
        w.write(&mut o, true).unwrap();
        let raw = o.into_inner();
        let e = exif::Reader::new().read_raw(raw.clone()).unwrap();
        let x = rebuild_exif(&e, 8, 4).unwrap();
        let p = Pix { w: 8, h: 4, data: vec![200; 8 * 4 * 4], opaque: true };
        for f in [Fmt::Jpeg, Fmt::Png, Fmt::Webp] {
            let b = encode_with(&p, f, 0.9, Some(&x)).unwrap();
            let e = crate::decode::read_exif(&b).unwrap_or_else(|| panic!("{f:?}"));
            let s = |t| e.get_field(t, In::PRIMARY).map(|f| f.display_value().to_string());
            assert_eq!((s(Tag::Model).unwrap().as_str(), s(Tag::FNumber).unwrap().as_str()), ("\"Deneme 5\"", "2.8"), "{f:?}");
            assert_eq!((crate::decode::exif_orient(&e), s(Tag::PixelXDimension).as_deref(), s(Tag::MakerNote)), (1, Some("8"), None), "{f:?}");
            assert!(s(Tag::GPSLatitudeRef).is_some());
            // Görüntü hâlâ açılıyor
            assert!(image::load_from_memory(&b).is_ok(), "{f:?}");
        }
        // Dosyadan dosyaya: dışa aktarmanın, toplu işin ve boyut küçültmenin izlediği yol
        let d = std::env::temp_dir().join(format!("better-exif-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("kaynak.jpg");
        let turned = [&[0xFF, 0xD8, 0xFF, 0xE1][..], &(raw.len() as u16 + 8).to_be_bytes(), b"Exif\0\0", &raw, &encode(&p, Fmt::Jpeg, 0.9).unwrap()[2..]].concat();
        std::fs::write(&src, turned).unwrap();
        let tall = crate::decode::decode(&crate::decode::Req::full(&src)).unwrap().pix;
        assert_eq!((tall.w, tall.h), (4, 8)); // yön uygulandı
        let model = |b: &[u8]| {
            let e = crate::decode::read_exif(b).expect("çekim bilgisi yok");
            (e.get_field(Tag::Model, In::PRIMARY).map(|f| f.display_value().to_string()), crate::decode::exif_orient(&e))
        };
        for f in [Fmt::Jpeg, Fmt::Png, Fmt::Webp] {
            let x = carry_exif(&src, tall.w, tall.h);
            let to = save_with(&tall, &crate::guvenli::Out::beside(&src, "-kopya", f.ext()), f, 0.9, x.as_deref()).unwrap();
            assert_eq!(model(&std::fs::read(&to).unwrap()), (Some("\"Deneme 5\"".into()), 1), "{f:?}");
            let back = crate::decode::decode(&crate::decode::Req::full(&to)).unwrap().pix;
            assert_eq!((back.w, back.h), (4, 8), "{f:?}: kopya yan dönmemeli");
        }
        let (small, ..) = jpeg_under(&tall, 2000, Some(&src)).unwrap();
        assert!(small.len() <= 2000);
        assert_eq!(model(&small).0.as_deref(), Some("\"Deneme 5\""));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn orientation_composes() {
        assert_eq!(compose_orientation(1, 1, false, false), 6);
        assert_eq!(compose_orientation(6, 1, false, false), 3);
        assert_eq!(compose_orientation(6, 3, false, false), 1);
        assert_eq!(compose_orientation(1, 0, true, false), 2);
        for o in 1..=8 {
            // EXIF ile döndürme, pikselleri döndürmekle aynı sonucu vermeli.
            for rot in 0..4 {
                for f in [(false, false), (true, false), (false, true), (true, true)] {
                    let src = || Pix { w: 3, h: 2, data: (0..24).collect(), opaque: true };
                    let a = transform(orient(src(), o).unwrap(), rot, f.0, f.1).unwrap();
                    let b = orient(src(), compose_orientation(o, rot, f.0, f.1)).unwrap();
                    assert_eq!((a.w, a.h, &a.data), (b.w, b.h, &b.data), "{o} {rot} {f:?}");
                }
            }
        }
    }
    #[test]
    fn jpeg_lossless_ops() {
        let p = Pix { w: 32, h: 16, data: (0..32 * 16).flat_map(|i| [i as u8, 100, 200, 255]).collect(), opaque: true };
        let j = encode(&p, Fmt::Jpeg, 0.9).unwrap();
        let r = jpeg_set_orientation(&j, 6).unwrap();
        assert_eq!(crate::decode::read_exif(&r).map(|e| crate::decode::exif_orient(&e)), Some(6));
        let r2 = jpeg_set_orientation(&r, 3).unwrap();
        assert_eq!(r2.len(), r.len());
        let s = strip_metadata(&r).unwrap();
        assert_eq!(crate::decode::read_exif(&s).map(|e| crate::decode::exif_orient(&e)), Some(6));
        let tail = |v: &[u8]| v[segments(v).unwrap().1..].to_vec();
        assert_eq!(tail(&j), tail(&s));
        assert!(jpeg_under(&p, 800, None).unwrap().0.len() <= 800);
    }
    /// Görüntünün arkasına eklenen veri (ikinci görüntü, video) ve taramalar arasındaki yorumlar da gider; aşamalı dosya bütün kalır.
    #[test]
    fn jpeg_tail_is_removed() {
        let p = Pix { w: 32, h: 16, data: (0..32 * 16).flat_map(|i| [i as u8, 100, 200, 255]).collect(), opaque: true };
        let j = encode(&p, Fmt::Jpeg, 0.9).unwrap();
        let second = [&j[..2], &exif_seg(6), b"\xff\xfe\0\x0fGPS 41.0 29.0", &j[2..]].concat();
        for tail in [second, b"\0\0\0\x18ftypmp42 GPS 41.0 29.0".to_vec(), b"GPS 41.0 29.0".to_vec()] {
            let s = strip_metadata(&[&j[..], &tail].concat()).unwrap();
            assert!(!s.windows(3).any(|w| w == b"GPS"));
            assert_eq!(s[s.len() - 2..], [0xFF, 0xD9]);
            assert_eq!(image::load_from_memory(&s).unwrap().into_rgb8(), image::load_from_memory(&j).unwrap().into_rgb8());
        }
        // Aşamalı JPEG: birden çok tarama, arada yorum
        let scan = |a: u8, b: u8, d: u8| [&b"\xff\xda\0\x08\x01\x01\0"[..], &[a, b, 0, d]].concat();
        let table = |k: u8, v: u8| [&b"\xff\xc4\0\x14"[..], &[k, 1], &[0; 15], &[v]].concat();
        let j = [&b"\xff\xd8\xff\xdb\0\x43\0"[..], &[16; 64], b"\xff\xc2\0\x0b\x08\0\x08\0\x08\x01\x01\x11\0", &table(0, 5), &scan(0, 0, 0x53), &table(16, 0), &scan(1, 5, 0x7f), &scan(6, 63, 0x7f), b"\xff\xd9"].concat();
        let j = &j[..];
        let sos: Vec<usize> = j.windows(2).enumerate().filter(|(_, w)| *w == [0xFF, 0xDA]).map(|w| w.0).collect();
        assert!(sos.len() > 2);
        let k = [&j[..sos[1]], b"\xff\xfe\0\x0fGPS 41.0 29.0", &j[sos[1]..], b"GPS"].concat();
        let s = strip_metadata(&k).unwrap();
        assert!(!s.windows(3).any(|w| w == b"GPS"));
        assert_eq!(image::load_from_memory(&s).unwrap().into_rgb8(), image::load_from_memory(j).unwrap().into_rgb8());
        // Sonu eksik dosya da sonsuza dek dönmez
        assert!(strip_metadata(&j[..j.len() - 3]).is_ok());
    }
    /// PNG ve WebP kopyası yan yatmaz; başka hiçbir bilgi kalmaz.
    #[test]
    fn stripped_copies_keep_their_direction() {
        let p = Pix { w: 8, h: 4, data: vec![200; 8 * 4 * 4], opaque: true };
        let mut w = exif::experimental::Writer::new();
        let f = [
            exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"GIZLI".to_vec()]) },
            exif::Field { tag: exif::Tag::Orientation, ifd_num: exif::In::PRIMARY, value: exif::Value::Short(vec![6]) },
        ];
        f.iter().for_each(|x| w.push_field(x));
        let mut x = std::io::Cursor::new(vec![]);
        w.write(&mut x, false).unwrap();
        for f in [Fmt::Jpeg, Fmt::Png, Fmt::Webp] {
            let b = [encode_with(&p, f, 0.9, Some(x.get_ref())).unwrap(), b"GIZLI ek".to_vec()].concat();
            let s = strip_metadata(&b).unwrap();
            let e = crate::decode::read_exif(&s).unwrap_or_else(|| panic!("{f:?}"));
            assert_eq!((crate::decode::exif_orient(&e), e.fields().count()), (6, 1), "{f:?}");
            assert!(!s.windows(5).any(|w| w == b"GIZLI"), "{f:?}");
            assert!(image::load_from_memory(&s).is_ok(), "{f:?}");
            // Yönü olmayan dosyaya bilgi eklenmez
            let s = strip_metadata(&encode(&p, f, 0.9).unwrap()).unwrap();
            assert!(crate::decode::read_exif(&s).is_none(), "{f:?}");
        }
    }
    #[test]
    fn png_alpha_and_ico() {
        let mut d = vec![0u8; 64 * 64 * 4];
        for y in 10..20 {
            for x in 5..30 {
                d[(y * 64 + x) * 4..][..4].copy_from_slice(&[0, 0, 128, 128]);
            }
        }
        let p = Pix { w: 64, h: 64, data: d, opaque: false };
        assert_eq!(trim_box(&p), Some((5, 10, 25, 10)));
        for f in [Fmt::Png, Fmt::Webp, Fmt::Tiff] {
            let v = encode(&p, f, 1.0).unwrap();
            let i = image::load_from_memory(&v).unwrap().into_rgba8();
            assert_eq!(i.get_pixel(6, 12).0, [255, 0, 0, 128], "{f:?}");
            assert_eq!(i.get_pixel(0, 0).0[3], 0);
        }
        assert_eq!(ico(&p).unwrap()[4], 5);
    }
    #[test]
    fn matrix_identity() {
        let mut p = Pix { w: 2, h: 1, data: vec![10, 20, 30, 255, 200, 100, 50, 255], opaque: true };
        apply(&mut p, &Adjust::default().matrix());
        assert_eq!(p.data, vec![10, 20, 30, 255, 200, 100, 50, 255]);
        apply(&mut p, &Adjust { saturation: -1.0, ..Default::default() }.matrix());
        assert!(p.data[0].abs_diff(p.data[2]) <= 1);
    }
}
