//! Kaydetme, dönüştürme ve biçime özel kayıpsız işlemler.
use crate::decode::{orient, shrink, wic, Pix, Res};
use crate::util::par_rows;
use std::path::Path;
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
}
impl Adjust {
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
        let t = [1.0 + 0.18 * self.temp, 1.0 + 0.02 * self.temp, 1.0 - 0.18 * self.temp];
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
pub fn transform(p: Pix, rot: u8, fh: bool, fv: bool) -> Pix {
    let p = orient(p, [1, 6, 3, 8][rot as usize & 3]);
    let p = if fh { orient(p, 2) } else { p };
    if fv { orient(p, 4) } else { p }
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
    if f == Fmt::Webp {
        let mut v = Vec::with_capacity(p.data.len());
        for c in p.data.chunks_exact(4) {
            let a = c[3] as u32;
            let un = |x: u8| if a == 0 { 0 } else { ((x as u32 * 255 + a / 2) / a).min(255) as u8 };
            v.extend_from_slice(&[un(c[2]), un(c[1]), un(c[0]), c[3]]);
        }
        let mut out = vec![];
        image::codecs::webp::WebPEncoder::new_lossless(&mut out).encode(&v, p.w, p.h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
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
        let en = w.CreateEncoder(&id, std::ptr::null()).map_err(|_| if f == Fmt::Heic { "HEIC kaydetmek için Windows'un HEIF/HEVC eklentileri gerekiyor".to_string() } else { "Kodlayıcı bulunamadı".into() })?;
        en.Initialize(&st, WICBitmapEncoderNoCache).map_err(e2s)?;
        let (mut fr, mut bag) = (None, None);
        en.CreateNewFrame(&mut fr, &mut bag).map_err(e2s)?;
        let fr = fr.ok_or("Kodlayıcı açılamadı")?;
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
    crate::util::write_atomic(dst, &encode(p, f, q)?).map_err(|e| format!("Kaydedilemedi: {e}"))
}
/// Dosya boyutu hedefin altında kalan en yüksek kaliteyi arar; gerekirse ölçüyü de küçültür.
pub fn jpeg_under(p: &Pix, limit: usize) -> Res<(Vec<u8>, f32, (u32, u32))> {
    let mut cur = Pix { w: p.w, h: p.h, data: p.data.clone(), opaque: p.opaque };
    loop {
        let (mut lo, mut hi) = (0.45f32, 0.97f32);
        let mut best = None;
        for _ in 0..6 {
            let q = (lo + hi) / 2.0;
            let v = encode(&cur, Fmt::Jpeg, q)?;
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
            return Err("Bu boyuta küçültülemiyor".into());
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

/// JPEG bölümlerini gezer: (işaret, bölüm başlangıcı, bölüm sonu). SOS'ta durur.
fn segments(b: &[u8]) -> Res<(Vec<(u8, usize, usize)>, usize)> {
    let bad = || "JPEG yapısı bozuk".to_string();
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
            return Err("Bu dosyanın EXIF bölümünde yön etiketi yok; döndürülmüş kopyayı dışa aktarabilirsiniz".into());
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
    if b.starts_with(&[0xFF, 0xD8]) {
        let o = crate::decode::read_exif(b).map(|e| crate::decode::exif_orient(&e)).unwrap_or(1);
        let (segs, sos) = segments(b)?;
        let mut out = b[..2].to_vec();
        if o > 1 {
            out.extend(exif_seg(o)); // görüntü yan yatmasın
        }
        for (m, s, e) in segs {
            let icc = m == 0xE2 && b[s + 4..e].starts_with(b"ICC_PROFILE");
            let keep = !(0xE1..=0xEF).contains(&m) && m != 0xFE || icc || m == 0xEE;
            if keep {
                out.extend_from_slice(&b[s..e]);
            }
        }
        out.extend_from_slice(&b[sos..]);
        return Ok(out);
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut out = b[..8].to_vec();
        let mut i = 8;
        while i + 12 <= b.len() {
            let l = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            let e = i.checked_add(12 + l).filter(|e| *e <= b.len()).ok_or("PNG yapısı bozuk")?;
            if !matches!(&b[i + 4..i + 8], b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
                out.extend_from_slice(&b[i..e]);
            }
            i = e;
        }
        return Ok(out);
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        let mut out = b[..12].to_vec();
        let mut i = 12;
        while i + 8 <= b.len() {
            let l = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
            let e = i.checked_add(8 + l + (l & 1)).filter(|e| *e <= b.len()).ok_or("WebP yapısı bozuk")?;
            let id = &b[i..i + 4];
            if id != b"EXIF" && id != b"XMP " {
                let at = out.len();
                out.extend_from_slice(&b[i..e]);
                if id == b"VP8X" {
                    out[at + 8] &= !0x0C; // EXIF ve XMP bayrakları
                }
            }
            i = e;
        }
        let n = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&n.to_le_bytes());
        return Ok(out);
    }
    Err("Bu biçimde bilgi temizleme desteklenmiyor".into())
}

#[cfg(test)]
mod tests {
    use super::*;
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
                    let a = transform(orient(src(), o), rot, f.0, f.1);
                    let b = orient(src(), compose_orientation(o, rot, f.0, f.1));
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
        assert!(jpeg_under(&p, 800).unwrap().0.len() <= 800);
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
