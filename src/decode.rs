//! Görüntü çözme. Öncelik hız: JPEG ekran boyutunda ön çözülür, RAW dosyalarda gömülü
//! önizleme kullanılır, tam çözünürlük yalnızca gerektiğinde hazırlanır.
//! Sıra: biçime özel çözücü → WIC → `image` → FFmpeg (libmpv).
use crate::dil::tr;
use crate::trf;
use crate::formats::{kind_at, Kind};
use crate::sinir::{self, area, check, zeroed};
use crate::util::{ext_of, par_rows, pcw, wpath};
use std::cell::OnceCell;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use windows::core::{Interface, GUID};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

/// BGRA, önceden çarpılmış alfa, satır adımı w*4.
pub struct Pix {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
    pub opaque: bool,
}
/// Doğrusal ışık RGBA (EXR/HDR).
pub struct HdrPix {
    pub w: u32,
    pub h: u32,
    pub data: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Req {
    pub path: PathBuf,
    /// Ön çözüm için hedef kutu; `None` tam çözünürlük.
    pub max: Option<(u32, u32)>,
    /// Sayfa; `u32::MAX` "en uygunu seç" demektir (simgelerde en büyüğü).
    pub page: u32,
    /// RAW: gömülü önizleme yerine algılayıcı verisini işle.
    pub develop: bool,
    /// PSD: yalnızca bu katman.
    pub layer: Option<usize>,
    /// SVG: uzun kenarın piksel boyu.
    pub svg_px: u32,
}
impl Req {
    pub fn full(p: &Path) -> Req {
        Req { path: p.into(), max: None, page: u32::MAX, develop: false, layer: None, svg_px: 0 }
    }
    /// Görüntüleyicide ilk açılış: belgeler birinci sayfadan başlar.
    pub fn open(p: &Path) -> Req {
        Req { page: if kind_at(p).paged() { 0 } else { u32::MAX }, ..Req::full(p) }
    }
}
#[derive(Default, Clone)]
pub struct Info {
    pub nat: (u32, u32),
    pub full: bool,
    pub page: u32,
    pub pages: u32,
    pub page_sizes: Vec<(u32, u32)>,
    pub layers: Vec<String>,
    pub animated: bool,
    pub facts: Vec<(String, String)>,
    pub embedded: bool,
}
pub struct Out {
    pub pix: Arc<Pix>,
    pub hdr: Option<Arc<HdrPix>>,
    pub info: Info,
}
pub type Res<T> = Result<T, String>;
fn es<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------------------------------------------------------------- WIC

thread_local! { static WIC: OnceCell<IWICImagingFactory> = const { OnceCell::new() }; }
pub fn wic() -> IWICImagingFactory {
    WIC.with(|w| {
        w.get_or_init(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC kullanılamıyor")
        })
        .clone()
    })
}
fn wic_open(bytes: &[u8]) -> windows::core::Result<(IWICStream, IWICBitmapDecoder)> {
    unsafe {
        let f = wic();
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        Ok((s, d))
    }
}
fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}
pub fn icc_name(p: &[u8]) -> Option<String> {
    for i in 0..be32(p, 128)?.min(100) {
        let at = 132 + i * 12;
        if p.get(at..at + 4)? == b"desc" {
            let d = p.get(be32(p, at + 4)?..)?;
            let s = if d.starts_with(b"mluc") {
                let (len, off) = (be32(d, 20)?, be32(d, 24)?);
                let u: Vec<u16> = d.get(off..off.checked_add(len)?)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            } else {
                String::from_utf8_lossy(d.get(12..be32(d, 8)?.checked_add(12)?)?).into_owned()
            };
            return Some(s.trim_end_matches('\0').trim().to_string());
        }
    }
    None
}

fn swap_dims(o: u8, (w, h): (u32, u32)) -> (u32, u32) {
    if o >= 5 { (h, w) } else { (w, h) }
}
/// Oranı koruyarak kutuya sığdırır, asla büyütmez.
pub fn fit((w, h): (u32, u32), (mw, mh): (u32, u32)) -> (u32, u32) {
    let k = (mw as f64 / w.max(1) as f64).min(mh as f64 / h.max(1) as f64).min(1.0);
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

pub fn wic_frame(frame: &IWICBitmapFrameDecode, max: Option<(u32, u32)>, orient: u8, facts: &mut Vec<(String, String)>) -> Res<(Pix, (u32, u32))> {
    unsafe {
        let f = wic();
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).map_err(es)?;
        if w == 0 || h == 0 {
            return Err(tr("Boş görüntü", "Empty image").into());
        }
        let nat = (w, h);
        let mut src: IWICBitmapSource = frame.cast().map_err(es)?;
        if let Some(m) = max {
            let (tw, th) = fit(nat, swap_dims(orient, m));
            // En az %25 küçülme yoksa ölçeklemeye değmez, doğrudan tam çözülür.
            if (tw as f32) < w as f32 * 0.75 {
                let sc = f.CreateBitmapScaler().map_err(es)?;
                // JPEG'de WIC bu adımı DCT düzeyinde küçülterek yapar: asıl hız buradan gelir.
                sc.Initialize(&src, tw, th, WICBitmapInterpolationModeFant).map_err(es)?;
                src = sc.cast().map_err(es)?;
                (w, h) = (tw, th);
            }
        }
        let pf = frame.GetPixelFormat().map_err(es)?;
        let mut alpha = true;
        if let Ok(ci) = f.CreateComponentInfo(&pf) {
            if let Ok(pi) = ci.cast::<IWICPixelFormatInfo2>() {
                alpha = pi.SupportsTransparency().map(|b| b.as_bool()).unwrap_or(true);
                if let Ok(b) = pi.GetBitsPerPixel() {
                    let ch = pi.GetChannelCount().unwrap_or(0);
                    facts.push((tr("Bit derinliği", "Bit depth").into(), if ch > 0 { trf!("{} bit × {ch} kanal", "{} bit × {ch} channels", b / ch) } else { trf!("{b} bit (paletli)", "{b} bit (palette)") }));
                    if b <= 8 && pf != GUID_WICPixelFormat8bppGray {
                        alpha = true; // palette saydam renk olabilir
                    }
                }
            }
        }
        // Gömülü renk profili sRGB değilse sRGB'ye dönüştür.
        let mut managed = false;
        let mut n = 0u32;
        if frame.GetColorContexts(&mut [], &mut n).is_ok() && n > 0 && n < 16 {
            let mut v: Vec<Option<IWICColorContext>> = (0..n).map(|_| f.CreateColorContext().ok()).collect();
            if frame.GetColorContexts(&mut v, &mut n).is_ok() {
                for c in v.iter().flatten() {
                    let ty = c.GetType().unwrap_or(WICColorContextUninitialized);
                    let (mut need, mut name) = (false, String::new());
                    if ty == WICColorContextProfile {
                        let mut len = 0u32;
                        let _ = c.GetProfileBytes(&mut [], &mut len);
                        let mut b = vec![0u8; len as usize];
                        if len > 0 && c.GetProfileBytes(&mut b, &mut len).is_ok() {
                            name = icc_name(&b).unwrap_or_else(|| tr("Gömülü ICC", "Embedded ICC").into());
                            need = !name.to_lowercase().contains("srgb");
                        }
                    } else if ty == WICColorContextExifColorSpace && c.GetExifColorSpace().unwrap_or(1) == 2 {
                        name = "Adobe RGB".into();
                        need = true;
                    }
                    if !name.is_empty() {
                        facts.push((tr("Renk profili", "Color profile").into(), name));
                    }
                    if need {
                        let run = || -> windows::core::Result<IWICBitmapSource> {
                            let dst = f.CreateColorContext()?;
                            dst.InitializeFromExifColorSpace(1)?;
                            let t = f.CreateColorTransformer()?;
                            t.Initialize(&src, c, &dst, &GUID_WICPixelFormat32bppBGRA)?;
                            t.cast()
                        };
                        if let Ok(s) = run() {
                            src = s;
                            managed = true;
                        }
                    }
                    if ty != WICColorContextUninitialized {
                        break;
                    }
                }
            }
        }
        if !managed {
            let c = f.CreateFormatConverter().map_err(es)?;
            let dst: GUID = if alpha { GUID_WICPixelFormat32bppPBGRA } else { GUID_WICPixelFormat32bppBGR };
            c.Initialize(&src, &dst, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).map_err(es)?;
            src = c.cast().map_err(es)?;
        }
        // Önceden yüklenen komşular için devasa kaynaklar atlanır: küçültülse bile tamamı okunur.
        if area(nat.0, nat.1, 1) > 150_000_000 {
            sinir::room(area(nat.0, nat.1, 4))?;
        }
        let mut data = zeroed(area(w, h, 4))?;
        // Şerit şerit kopyalanır; kullanıcı görüntüyü geçtiyse kalanı çözülmez.
        let band = (h / 16).max(64);
        for (i, part) in data.chunks_mut((band * w * 4) as usize).enumerate() {
            check()?;
            let y = i as u32 * band;
            let rc = WICRect { X: 0, Y: y as i32, Width: w as i32, Height: band.min(h - y) as i32 };
            src.CopyPixels(&rc, w * 4, part).map_err(es)?;
        }
        let mut pix = Pix { w, h, data, opaque: !alpha };
        finish_alpha(&mut pix, managed && alpha);
        Ok((pix, nat))
    }
}
/// Alfa kanalını düzenler: opaksa 255 yazar, gerekliyse önceden çarpar, gerçekten saydam mı bakar.
fn finish_alpha(p: &mut Pix, premul: bool) {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let st = p.w as usize * 4;
    if p.opaque {
        par_rows(&mut p.data, st, |_, r| r.chunks_exact_mut(4).for_each(|c| c[3] = 255));
        return;
    }
    let trans = AtomicBool::new(false);
    par_rows(&mut p.data, st, |_, r| {
        if r.chunks_exact(4).all(|c| c[3] == 255) {
            return;
        }
        trans.store(true, Relaxed);
        if premul {
            for c in r.chunks_exact_mut(4) {
                let a = c[3] as u32;
                if a != 255 {
                    for v in &mut c[..3] {
                        *v = ((*v as u32 * a + 127) / 255) as u8;
                    }
                }
            }
        }
    });
    p.opaque = !trans.load(Relaxed);
}
/// EXIF yönünü (1-8) piksellere uygular.
pub fn orient(p: Pix, o: u8) -> Res<Pix> {
    if !(2..=8).contains(&o) {
        return Ok(p);
    }
    let (w, h) = (p.w as usize, p.h as usize);
    let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = zeroed(p.data.len() as u64)?;
    let src = &p.data;
    par_rows(&mut out, nw * 4, |y, row| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let (sx, sy) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let i = (sy * w + sx) * 4;
            d.copy_from_slice(&src[i..i + 4]);
        }
    });
    Ok(Pix { w: nw as u32, h: nh as u32, data: out, opaque: p.opaque })
}
/// Kutu süzgeciyle küçültme.
pub fn shrink(p: &Pix, tw: u32, th: u32) -> Pix {
    let (tw, th) = (tw.clamp(1, p.w), th.clamp(1, p.h));
    let mut out = vec![0u8; tw as usize * th as usize * 4];
    let (w, h) = (p.w as usize, p.h as usize);
    par_rows(&mut out, tw as usize * 4, |y, row| {
        let y0 = y * h / th as usize;
        let y1 = ((y + 1) * h / th as usize).max(y0 + 1);
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let x0 = x * w / tw as usize;
            let x1 = ((x + 1) * w / tw as usize).max(x0 + 1);
            let mut s = [0u64; 4];
            for yy in y0..y1 {
                for c in p.data[(yy * w + x0) * 4..(yy * w + x1) * 4].chunks_exact(4) {
                    for k in 0..4 {
                        s[k] += c[k] as u64;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            for k in 0..4 {
                d[k] = (s[k] / n) as u8;
            }
        }
    });
    Pix { w: tw, h: th, data: out, opaque: p.opaque }
}
pub fn from_rgba(w: u32, h: u32, mut data: Vec<u8>, premultiplied: bool) -> Pix {
    par_rows(&mut data, w as usize * 4, |_, r| r.chunks_exact_mut(4).for_each(|c| c.swap(0, 2)));
    let mut p = Pix { w, h, data, opaque: false };
    finish_alpha(&mut p, !premultiplied);
    p
}

// ---------------------------------------------------------------- EXIF

pub fn read_exif(bytes: &[u8]) -> Option<exif::Exif> {
    let mut r = exif::Reader::new();
    r.continue_on_error(true);
    match r.read_from_container(&mut Cursor::new(bytes)) {
        Ok(e) => Some(e),
        Err(exif::Error::PartialResult(p)) => Some(p.into_inner().0),
        Err(_) => None,
    }
}
pub fn exif_orient(e: &exif::Exif) -> u8 {
    e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)).filter(|v| (1..=8).contains(v)).unwrap_or(1) as u8
}

// ---------------------------------------------------------------- Dağıtıcı

/// Uzantıya değil içeriğe güvenir: yanlış adlandırılmış dosyalar da açılır.
pub fn sniff(b: &[u8], ext: Kind) -> Kind {
    let ftyp = b.len() > 12 && &b[4..8] == b"ftyp";
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Kind::Jpeg
    } else if b.starts_with(b"\x89PNG") {
        Kind::Png
    } else if b.starts_with(b"GIF8") {
        Kind::Gif
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        Kind::Webp
    } else if b.starts_with(b"8BPS") {
        Kind::Psd
    } else if b.starts_with(&[0xFF, 0x0A]) || b.starts_with(b"\0\0\0\x0CJXL ") {
        Kind::Jxl
    } else if b.starts_with(&[0x76, 0x2F, 0x31, 0x01]) || b.starts_with(b"#?R") {
        Kind::Hdr
    } else if ftyp && matches!(&b[8..12], b"heic" | b"heix" | b"mif1" | b"msf1" | b"avif" | b"avis" | b"hevc") {
        Kind::Heif
    } else if (b.starts_with(b"II*\0") || b.starts_with(b"MM\0*")) && ext != Kind::Raw {
        Kind::Tiff
    } else if matches!(b.trim_ascii_start().first(), Some(b'<' | 0xEF)) && b[..b.len().min(4096)].windows(4).any(|w| w == b"<svg") {
        Kind::Svg
    } else if matches!(ext, Kind::Jpeg | Kind::Png | Kind::Gif | Kind::Webp | Kind::Psd | Kind::Jxl | Kind::Hdr | Kind::Heif | Kind::Tiff) {
        Kind::Other
    } else {
        ext
    }
}
pub fn read_file(p: &Path) -> Res<Vec<u8>> {
    std::fs::read(p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => tr("Dosya bulunamadı", "File not found").into(),
        std::io::ErrorKind::PermissionDenied => tr("Bu dosyayı okuma izniniz yok", "You don't have permission to read this file").into(),
        _ => trf!("Dosya okunamadı: {e}", "The file couldn't be read: {e}"),
    })
}

/// Ağdan gelen küçük görseller (kanal logoları).
pub fn from_memory(bytes: &[u8], size: u32) -> Res<Pix> {
    let mut info = Info::default();
    let rq = Req { max: Some((size, size)), ..Req::full(Path::new("logo")) };
    let kind = sniff(bytes, Kind::Other);
    let p = if kind == Kind::Svg { svg(&Req { svg_px: size, ..rq }, bytes)?.pix } else { Arc::new(wic_any(&rq, bytes, kind, &mut info).or_else(|_| by_image(&rq, bytes))?) };
    let (w, h) = fit((p.w, p.h), (size, size));
    Ok(shrink(&p, w.max(1), h.max(1)))
}
pub fn decode(rq: &Req) -> Res<Out> {
    let kind = kind_at(&rq.path);
    match kind {
        Kind::Pdf => return crate::pdf::decode(rq),
        Kind::Comic => {
            let (name, bytes, page, pages) = crate::arsiv::page(&rq.path, rq.page)?;
            let mut o = decode_bytes(&Req { path: name.into(), page: u32::MAX, ..rq.clone() }, &bytes, Kind::Other, false)?;
            (o.info.page, o.info.pages, o.info.animated) = (page, pages, false);
            o.info.page_sizes.clear();
            return Ok(o);
        }
        Kind::Paint => {
            let b = crate::arsiv::preview(&rq.path)?;
            let mut o = decode_bytes(rq, &b, Kind::Png, false)?;
            o.info.facts.insert(0, (tr("Kaynak", "Source").into(), tr("Dosyadaki birleşik görüntü", "Merged image in the file").into()));
            return Ok(o);
        }
        _ => {}
    }
    decode_bytes(rq, &read_file(&rq.path)?, kind, true)
}
/// `disk`: baytlar yoldaki dosyanın kendisi, yani son çare olarak FFmpeg o yolu açabilir.
fn decode_bytes(rq: &Req, bytes: &[u8], kind: Kind, disk: bool) -> Res<Out> {
    if bytes.is_empty() {
        return Err(tr("Dosya boş", "The file is empty").into());
    }
    let kind = sniff(bytes, kind);
    let mut info = Info { pages: 1, ..Default::default() };
    let ext = ext_of(&rq.path);
    let by_ext = matches!(ext.as_str(), "tga" | "icb" | "vda" | "qoi" | "pnm" | "pbm" | "pgm" | "ppm" | "pam" | "ff");
    let first = match kind {
        Kind::Svg => return svg(rq, bytes),
        Kind::Meta => match crate::metafile::eps_preview(bytes) {
            Some((true, w)) => return crate::metafile::decode(rq, w),
            Some((false, t)) => return decode_bytes(rq, t, Kind::Tiff, false),
            None if bytes.starts_with(b"%!") || bytes.starts_with(&[0xC5, 0xD0]) => return Err(tr("Bu EPS dosyasında önizleme yok. PDF olarak kaydedilirse açılır.", "This EPS file has no preview. It will open if saved as PDF.").into()),
            None => return crate::metafile::decode(rq, bytes),
        },
        Kind::Xcf => crate::xcf::decode(bytes, &mut info),
        Kind::Hdr => return hdr(rq, bytes),
        Kind::Raw => raw(rq, bytes, &mut info),
        Kind::Psd => psd(rq, bytes, &mut info),
        Kind::Jxl => jxl(bytes, &mut info),
        Kind::Other if by_ext => by_image(rq, bytes),
        Kind::Png => png(rq, bytes, &mut info),
        _ => wic_any(rq, bytes, kind, &mut info),
    };
    let halt = |e: &str| e == sinir::GONE || e == sinir::LATER || e == sinir::BIG;
    let pix = match first {
        Ok(p) => p,
        Err(e) if halt(&e) => return Err(e),
        Err(_) => {
            let keep = std::mem::take(&mut info);
            info.pages = 1;
            by_image(rq, bytes)
                .or_else(|e| if halt(&e) { Err(e) } else if matches!(kind, Kind::Raw | Kind::Psd | Kind::Other) { wic_any(rq, bytes, kind, &mut info) } else { Err(String::new()) })
                .or_else(|e| {
                    if halt(&e) || !disk {
                        return Err(e);
                    }
                    info = Info { pages: 1, facts: keep.facts, ..Default::default() };
                    crate::mpv::decode_still(&rq.path)
                })
                .map_err(|e| if halt(&e) { e } else { trf!("Bu {} dosyası açılamadı. Bozuk ya da desteklenmeyen bir tür olabilir.", "This {} file couldn't be opened. It may be damaged or of an unsupported kind.", ext.to_uppercase()) })?
        }
    };
    if info.nat == (0, 0) {
        info.nat = (pix.w, pix.h);
        info.full = true;
    }
    info.animated = match kind {
        Kind::Gif => gif_animated(bytes),
        Kind::Png => png_animated(bytes),
        Kind::Webp => bytes.get(12..16) == Some(b"VP8X") && bytes.get(20).is_some_and(|f| f & 2 != 0),
        _ => info.animated,
    };
    // Ön izleme istendiyse ve sonuç çok büyükse GPU belleğini harcamamak için küçült.
    let pix = match rq.max {
        Some(m) if info.full && pix.w as u64 * pix.h as u64 > 24_000_000 => {
            let (tw, th) = fit((pix.w, pix.h), m);
            info.full = false;
            shrink(&pix, tw, th)
        }
        _ => pix,
    };
    Ok(Out { pix: Arc::new(pix), hdr: None, info })
}

fn png(rq: &Req, bytes: &[u8], info: &mut Info) -> Res<Pix> {
    let o = read_exif(bytes).map_or(1, |e| exif_orient(&e));
    let Some((p, nat, fact)) = crate::png_hizli::decode(bytes, rq.max.map(|m| swap_dims(o, m)))? else { return wic_any(rq, bytes, Kind::Png, info) };
    info.facts.push((tr("Bit derinliği", "Bit depth").into(), fact));
    info.full = (p.w, p.h) == nat;
    info.nat = swap_dims(o, nat);
    orient(p, o)
}
fn wic_any(rq: &Req, bytes: &[u8], kind: Kind, info: &mut Info) -> Res<Pix> {
    let (_s, d) = wic_open(bytes).map_err(es)?;
    unsafe {
        let n = d.GetFrameCount().map_err(es)?.max(1);
        let mut page = if rq.page == u32::MAX { 0 } else { rq.page.min(n - 1) };
        if matches!(kind, Kind::Tiff | Kind::Ico) {
            info.pages = n;
            info.page_sizes = (0..n.min(512))
                .map(|i| {
                    let (mut w, mut h) = (0, 0);
                    if let Ok(f) = d.GetFrame(i) {
                        let _ = f.GetSize(&mut w, &mut h);
                    }
                    (w, h)
                })
                .collect();
            if kind == Kind::Ico && rq.page == u32::MAX {
                page = (0..info.page_sizes.len()).max_by_key(|i| info.page_sizes[*i].0).unwrap_or(0) as u32;
            }
        }
        info.page = page;
        let frame = d.GetFrame(page).map_err(es)?;
        // HEIF ve RAW çözücüleri yönü kendisi uygular.
        let o = match kind {
            Kind::Jpeg | Kind::Tiff | Kind::Webp | Kind::Png => read_exif(bytes).map(|e| exif_orient(&e)).unwrap_or(1),
            _ => 1,
        };
        info.facts.clear();
        let (p, nat) = wic_frame(&frame, rq.max, o, &mut info.facts)?;
        info.full = (p.w, p.h) == nat;
        info.nat = swap_dims(o, nat);
        orient(p, o)
    }
}
fn by_image(rq: &Req, bytes: &[u8]) -> Res<Pix> {
    let e = ext_of(&rq.path);
    let fmt = match e.as_str() {
        "icb" | "vda" => Some(image::ImageFormat::Tga),
        "ff" => Some(image::ImageFormat::Farbfeld),
        _ => image::guess_format(bytes).ok().or_else(|| image::ImageFormat::from_extension(&e)),
    };
    let (im, icc, o) = image_load(bytes, fmt.ok_or(tr("Bilinmeyen biçim", "Unknown format"))?)?;
    let im = im.into_rgba8();
    check()?;
    let (w, h) = im.dimensions();
    let mut data = im.into_raw();
    if let Some(icc) = icc.filter(|p| foreign(p)) {
        par_rows(&mut data, w as usize * 4, |_, r| r.chunks_exact_mut(4).for_each(|c| c.swap(0, 2)));
        if let Some(d) = to_srgb(w, h, &data, &GUID_WICPixelFormat32bppBGRA, &icc) {
            data = d;
        }
        let mut p = Pix { w, h, data, opaque: false };
        finish_alpha(&mut p, true);
        return orient(p, o);
    }
    orient(from_rgba(w, h, data, false), o)
}
/// Profil sRGB'den farklı mı?
pub fn foreign(icc: &[u8]) -> bool {
    icc.len() > 128 && !icc_name(icc).is_some_and(|n| n.to_lowercase().contains("srgb"))
}
/// Önceden çarpılmamış pikselleri gömülü profilden sRGB'ye çevirir; çıktı BGRA.
fn to_srgb(w: u32, h: u32, data: &[u8], fmt: &GUID, icc: &[u8]) -> Option<Vec<u8>> {
    let f = wic();
    let mut out = zeroed(area(w, h, 4)).ok()?;
    let run = |out: &mut [u8]| -> windows::core::Result<()> {
        unsafe {
            let src = f.CreateBitmapFromMemory(w, h, fmt, w * 4, data)?;
            let (a, b) = (f.CreateColorContext()?, f.CreateColorContext()?);
            a.InitializeFromMemory(icc)?;
            b.InitializeFromExifColorSpace(1)?;
            let t = f.CreateColorTransformer()?;
            t.Initialize(&src, &a, &b, &GUID_WICPixelFormat32bppBGRA)?;
            t.CopyPixels(std::ptr::null(), w * 4, out)
        }
    };
    run(&mut out).ok()?;
    Some(out)
}
/// `image` çözücüsü; boyut önce başlıktan okunur, bellek sınırı boş belleğe göre konur.
/// Sonuç: görüntü, gömülü renk profili, EXIF yönü.
fn image_load(bytes: &[u8], fmt: image::ImageFormat) -> Res<(image::DynamicImage, Option<Vec<u8>>, u8)> {
    let (w, h) = image::ImageReader::with_format(Cursor::new(bytes), fmt).into_dimensions().map_err(es)?;
    let px = if matches!(fmt, image::ImageFormat::OpenExr | image::ImageFormat::Hdr) { 16 } else { 4 };
    // Çözülmüş hâli ve dönüştürülmüş kopyası bir an birlikte durur.
    sinir::room(area(w, h, px * 2))?;
    let mut r = image::ImageReader::with_format(Cursor::new(bytes), fmt);
    let mut l = image::Limits::default();
    l.max_alloc = Some(sinir::cap().max(64 << 20));
    r.limits(l);
    use image::ImageDecoder;
    let mut d = r.into_decoder().map_err(es)?;
    let icc = d.icc_profile().ok().flatten();
    let o = d.orientation().map_or(1, |o| o.to_exif());
    Ok((image::DynamicImage::from_decoder(d).map_err(es)?, icc, o))
}

// ---------------------------------------------------------------- JPEG XL

fn jxl_open(bytes: &[u8]) -> Res<jxl_oxide::JxlImage> {
    let lim = jxl_oxide::AllocTracker::with_limit(sinir::cap().max(64 << 20) as usize);
    let mut im = jxl_oxide::JxlImage::builder().alloc_tracker(lim).read(Cursor::new(bytes)).map_err(es)?;
    sinir::room(area(im.width(), im.height(), 24))?;
    im.request_color_encoding(jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Relative));
    Ok(im)
}
fn jxl(bytes: &[u8], info: &mut Info) -> Res<Pix> {
    let im = jxl_open(bytes)?;
    info.animated = im.num_loaded_keyframes() > 1;
    let r = im.render_frame(0).map_err(es)?;
    check()?;
    jxl_pix(&r)
}
fn jxl_pix(r: &jxl_oxide::Render) -> Res<Pix> {
    let mut s = r.stream();
    let (w, h, c) = (s.width(), s.height(), s.channels() as usize);
    let mut buf = zeroed(area(w, h, c as u64))?;
    s.write_to_buffer(&mut buf);
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for p in buf.chunks_exact(c) {
        out.extend_from_slice(&match c {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        });
    }
    Ok(from_rgba(w, h, out, false))
}

// ---------------------------------------------------------------- RAW

/// Dosyanın içindeki en büyük JPEG önizlemesini bulur (üreticiden bağımsız çalışır).
pub fn embedded_jpeg(b: &[u8]) -> Option<(&[u8], u32, u32)> {
    let mut best: Option<(usize, u32, u32)> = None;
    let mut i = 0;
    while i + 4 < b.len() {
        match b[i..b.len() - 3].iter().position(|&c| c == 0xFF) {
            Some(p) => i += p,
            None => break,
        }
        if b[i + 1] == 0xD8 && b[i + 2] == 0xFF {
            if let Some((w, h, end)) = jpeg_size(&b[i..]) {
                if best.is_none_or(|(_, bw, bh)| w as u64 * h as u64 > bw as u64 * bh as u64) {
                    best = Some((i, w, h));
                }
                i += end;
                continue;
            }
        }
        i += 1;
    }
    best.map(|(o, w, h)| (&b[o..], w, h))
}
/// JPEG boyutu ve başlığın bittiği yer. Kayıpsız RAW akışları (SOF3) reddedilir.
fn jpeg_size(b: &[u8]) -> Option<(u32, u32, usize)> {
    let mut i = 2;
    loop {
        let (m, t) = (*b.get(i)?, *b.get(i + 1)?);
        if m != 0xFF {
            return None;
        }
        if t == 0xFF {
            i += 1;
            continue;
        }
        let l = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        match t {
            0xC0..=0xC2 => {
                let s = b.get(i + 4..i + 10)?;
                let (h, w) = (u16::from_be_bytes([s[1], s[2]]) as u32, u16::from_be_bytes([s[3], s[4]]) as u32);
                return if s[0] == 8 && w > 0 && h > 0 && matches!(s[5], 1 | 3) { Some((w, h, i)) } else { None };
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xD8..=0xDA => return None,
            _ => i += 2 + l.max(2),
        }
    }
}
fn raw(rq: &Req, bytes: &[u8], info: &mut Info) -> Res<Pix> {
    let ex = read_exif(bytes);
    if !rq.develop {
        if let Some((j, w, _)) = embedded_jpeg(bytes) {
            if w >= 1000 || rq.max.is_some_and(|m| w >= m.0 / 2) {
                let o = ex.as_ref().map(exif_orient).filter(|o| *o > 1).or_else(|| read_exif(j).map(|e| exif_orient(&e))).unwrap_or(1);
                if let Ok((_s, d)) = wic_open(j) {
                    let fr = unsafe { d.GetFrame(0) }.map_err(es)?;
                    let (p, nat) = wic_frame(&fr, rq.max, o, &mut info.facts)?;
                    info.nat = swap_dims(o, nat);
                    info.full = (p.w, p.h) == nat;
                    info.embedded = true;
                    return orient(p, o);
                }
            }
        }
    }
    let p = wic_any(&Req { max: None, ..rq.clone() }, bytes, Kind::Raw, info)?;
    // Bazı sürümler yönü uygular, bazıları uygulamaz: en-boy oranından anlaşılır.
    let o = ex.as_ref().map(exif_orient).unwrap_or(1);
    // Baş aşağı ya da aynalı çekimde oran değişmez; yönü doğru olan gömülü önizlemeyle karşılaştırılır.
    let turned = match o {
        5.. => p.w > p.h,
        2..=4 => embedded_jpeg(bytes).and_then(|(j, ..)| small(j, o)).is_some_and(|q| closer_turned(&p, &q, o)),
        _ => false,
    };
    let p = if turned { orient(p, o)? } else { p };
    info.nat = (p.w, p.h);
    info.full = true;
    Ok(p)
}

/// Gömülü önizlemenin yönü düzeltilmiş küçük kopyası.
fn small(j: &[u8], o: u8) -> Option<Pix> {
    let (_s, d) = wic_open(j).ok()?;
    let fr = unsafe { d.GetFrame(0) }.ok()?;
    orient(wic_frame(&fr, Some((64, 64)), 1, &mut vec![]).ok()?.0, o).ok()
}
/// Görüntü, yön uygulanınca mı doğru örneğe daha çok benziyor?
fn closer_turned(p: &Pix, good: &Pix, o: u8) -> bool {
    let grid = |p: &Pix| shrink(p, 16.min(p.w), 16.min(p.h));
    let diff = |a: &Pix, b: &Pix| if a.data.len() == b.data.len() { a.data.iter().zip(&b.data).map(|(a, b)| a.abs_diff(*b) as u32).sum() } else { u32::MAX };
    let (a, g) = (grid(p), grid(good));
    let as_is = diff(&a, &g);
    orient(a, o).is_ok_and(|t| diff(&t, &g) < as_is)
}

// ---------------------------------------------------------------- SVG

fn svg(rq: &Req, bytes: &[u8]) -> Res<Out> {
    use resvg::{tiny_skia, usvg};
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    let opt = usvg::Options { resources_dir: rq.path.parent().map(|p| p.to_path_buf()), ..Default::default() };
    // Yazı tipi taraması yavaştır; yalnızca metin içeren (ya da sıkıştırılmış) SVG'lerde yapılır.
    let text = bytes.starts_with(&[0x1f, 0x8b]) || bytes.windows(5).any(|w| w == b"<text" || w == b":text");
    let mut rs = usvg::Resolvers::default();
    if text {
        rs.font = FONTS.get_or_init(usvg::FontdbResolver::system);
    }
    // Dışarıdan gelen bir SVG ağdaki ya da başka klasördeki dosyaları açtıramaz.
    let (data, file) = (usvg::ImageHrefResolver::default_data_resolver(), usvg::ImageHrefResolver::default_string_resolver());
    rs.image_href = usvg::ImageHrefResolver {
        resolve_data: Box::new(move |mime, d, o, r| if href_size_ok(&d) { data(mime, d, o, r) } else { None }),
        resolve_string: Box::new(move |s, o, r| {
            let p = href_inside(s, o.resources_dir.as_deref()?)?;
            if href_size_ok(&std::fs::read(&p).ok()?) { file(&p.to_string_lossy(), o, r) } else { None }
        }),
    };
    let plain;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        plain = gunzip(bytes)?;
        &plain[..]
    } else {
        bytes
    };
    let t = usvg::Tree::from_data(bytes, &opt, &rs).map_err(|e| trf!("SVG okunamadı: {e}", "The SVG couldn't be read: {e}"))?;
    check()?;
    let (sw, sh) = (t.size().width(), t.size().height());
    let long = sw.max(sh);
    let k = if rq.svg_px > 0 {
        rq.svg_px as f32 / long
    } else if let Some((mw, mh)) = rq.max {
        (mw as f32 / sw).min(mh as f32 / sh)
    } else {
        1.0
    };
    let k = k.min(12000.0 / long);
    let (w, h) = (((sw * k).round() as u32).max(1), ((sh * k).round() as u32).max(1));
    sinir::room(area(w, h, 8))?;
    let mut pm = tiny_skia::Pixmap::new(w, h).ok_or(tr("SVG boyutu geçersiz", "Invalid SVG size"))?;
    resvg::render(&t, tiny_skia::Transform::from_scale(w as f32 / sw, h as f32 / sh), &mut pm.as_mut());
    let info = Info {
        nat: ((sw.round() as u32).max(1), (sh.round() as u32).max(1)),
        pages: 1,
        facts: vec![(tr("Tür", "Type").into(), tr("Vektör, her boyutta net", "Vector, sharp at any size").into())],
        ..Default::default()
    };
    Ok(Out { pix: Arc::new(from_rgba(w, h, pm.take(), true)), hdr: None, info })
}

/// SVG'nin gösterdiği görsel yalnızca kendi klasöründe (ya da altında) ve göreli yolla verilmişse açılır.
fn href_inside(s: &str, dir: &Path) -> Option<PathBuf> {
    let s = percent(s.split(['?', '#']).next()?);
    if s.contains(':') || s.starts_with(['/', '\\']) {
        return None; // sürücü, ağ yolu ya da adres
    }
    let mut p = dir.to_path_buf();
    for c in Path::new(&s).components() {
        match c {
            std::path::Component::Normal(n) => p.push(n),
            std::path::Component::CurDir => continue,
            _ => return None,
        }
        // Bağ, klasörün dışına ya da ağa çıkarabilir.
        use std::os::windows::fs::MetadataExt;
        if std::fs::symlink_metadata(&p).ok()?.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    let m = std::fs::metadata(&p).ok()?;
    (m.is_file() && m.len() < 256 << 20).then_some(p)
}
fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        let h = if b[i] == b'%' { s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) } else { None };
        o.push(h.unwrap_or(b[i]));
        i += if h.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&o).into_owned()
}
/// Gömülü görselin söylediği boyut makul mü (birkaç baytlık dosya gigabaytlar istetemesin).
fn href_size_ok(b: &[u8]) -> bool {
    let Ok(f) = image::guess_format(b) else { return true };
    image::ImageReader::with_format(Cursor::new(b), f).into_dimensions().map_or(true, |(w, h)| area(w, h, 1) <= 80_000_000)
}
fn gunzip(b: &[u8]) -> Res<Vec<u8>> {
    use std::io::Read;
    const MAX: u64 = 256 << 20;
    let mut o = vec![];
    flate2::read::GzDecoder::new(b).take(MAX + 1).read_to_end(&mut o).map_err(|_| tr("Sıkıştırılmış SVG bozuk", "The compressed SVG is damaged"))?;
    if o.len() as u64 > MAX { Err(tr("Bu SVG açılınca çok büyüyor, güvenlik için açılmadı", "This SVG grows too large when unpacked, so it wasn't opened for safety").into()) } else { Ok(o) }
}

// ---------------------------------------------------------------- HDR

fn hdr(rq: &Req, bytes: &[u8]) -> Res<Out> {
    let fmt = if bytes.starts_with(b"#?") { image::ImageFormat::Hdr } else { image::ImageFormat::OpenExr };
    let halt = |e: String| if e.starts_with('\u{1}') || e == sinir::BIG { e } else { tr("Bu HDR görüntü bozuk ya da eksik, açılamadı.", "This HDR image is damaged or incomplete and couldn't be opened.").into() };
    let mut im = image_load(bytes, fmt).map_err(halt)?.0;
    check()?;
    let nat = (im.width(), im.height());
    let mut full = true;
    if let Some(m) = rq.max {
        if nat.0 as u64 * nat.1 as u64 > 12_000_000 {
            let (w, h) = fit(nat, m);
            im = im.thumbnail_exact(w, h);
            full = false;
        }
    }
    let f = im.into_rgba32f();
    let (w, h) = f.dimensions();
    let hp = HdrPix { w, h, data: f.into_raw() };
    let peak = hp.data.chunks_exact(4).map(|c| c[0].max(c[1]).max(c[2])).filter(|v| v.is_finite()).fold(0.0, f32::max);
    let info = Info {
        nat,
        full,
        pages: 1,
        facts: vec![(tr("Bit derinliği", "Bit depth").into(), tr("Kayan nokta (HDR)", "Floating point (HDR)").into()), (tr("En parlak değer", "Brightest value").into(), crate::util::fmt_num(peak as f64, 2))],
        ..Default::default()
    };
    Ok(Out { pix: Arc::new(tonemap(&hp, 0.0)), hdr: Some(Arc::new(hp)), info })
}
/// Doğrusal → sRGB. Parlak bölgeler keskin kesilmek yerine yumuşak bir omuzla sıkıştırılır.
pub fn tonemap(h: &HdrPix, ev: f32) -> Pix {
    let k = 2f32.powf(ev);
    let lut: Vec<u8> = (0..=4096)
        .map(|i| {
            let x = i as f32 / 4096.0;
            let s = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
            (s * 255.0 + 0.5) as u8
        })
        .collect();
    let map = |v: f32| -> f32 {
        let v = v * k;
        let v = if v.is_nan() || v <= 0.0 { 0.0 } else if v <= 0.8 { v } else { 0.8 + 0.2 * (1.0 - (-(v - 0.8) / 0.6).exp()) };
        lut[(v * 4096.0).min(4096.0) as usize] as f32
    };
    let mut data = vec![0u8; h.data.len()];
    let w4 = h.w as usize * 4;
    par_rows(&mut data, w4, |y, row| {
        for (d, s) in row.chunks_exact_mut(4).zip(h.data[y * w4..].chunks_exact(4)) {
            let a = s[3].clamp(0.0, 1.0);
            for i in 0..3 {
                d[i] = (map(s[2 - i]) * a) as u8;
            }
            d[3] = (a * 255.0) as u8;
        }
    });
    let mut p = Pix { w: h.w, h: h.h, data, opaque: false };
    finish_alpha(&mut p, false);
    p
}

// ---------------------------------------------------------------- PSD

struct Rd<'a>(&'a [u8], usize);
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let e = self.1.checked_add(n).filter(|e| *e <= self.0.len()).ok_or(tr("PSD eksik", "The PSD is incomplete"))?;
        let s = &self.0[self.1..e];
        self.1 = e;
        Ok(s)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Res<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn len(&mut self, big: bool) -> Res<usize> {
        if big { Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()) as usize) } else { Ok(self.u32()? as usize) }
    }
    fn count(&mut self, big: bool) -> Res<usize> {
        if big { Ok(self.u32()? as usize) } else { Ok(self.u16()? as usize) }
    }
}
fn packbits(src: &[u8], out: &mut [u8]) {
    let (mut i, mut o) = (0, 0);
    while i < src.len() && o < out.len() {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let c = (n as usize + 1).min(out.len() - o).min(src.len() - i);
            out[o..o + c].copy_from_slice(&src[i..i + c]);
            i += c;
            o += c;
        } else if n != -128 {
            let c = ((1 - n as isize) as usize).min(out.len() - o);
            if let Some(&v) = src.get(i) {
                out[o..o + c].fill(v);
            }
            i += 1;
            o += c;
        }
    }
}
/// Bir kanalı 8 bite indirerek okur.
fn psd_plane(r: &mut Rd, comp: u16, w: usize, h: usize, depth: u16, big: bool, counts: Option<&[usize]>) -> Res<Vec<u8>> {
    let row = (w * depth as usize).div_ceil(8);
    let total = row.checked_mul(h).ok_or(tr("PSD boyutu geçersiz", "Invalid PSD size"))?;
    // Sıkıştırılmamış veri dosyada tam durmalı; yoksa bellek ayırmaya gerek yok.
    if comp == 0 && r.0.len() - r.1.min(r.0.len()) < total {
        return Err(tr("PSD eksik", "The PSD is incomplete").into());
    }
    let mut buf = zeroed(total as u64)?;
    match comp {
        0 => buf.copy_from_slice(r.take(total)?),
        1 => {
            let own: Vec<usize>;
            let c = match counts {
                Some(c) => c,
                None => {
                    own = (0..h).map(|_| r.count(big)).collect::<Res<_>>()?;
                    &own
                }
            };
            for y in 0..h {
                if y % 256 == 0 {
                    check()?;
                }
                packbits(r.take(c[y])?, &mut buf[y * row..(y + 1) * row]);
            }
        }
        _ => return Err(tr("Desteklenmeyen PSD sıkıştırması", "Unsupported PSD compression").into()),
    }
    Ok(match depth {
        8 => buf,
        16 => buf.chunks_exact(2).map(|c| c[0]).collect(),
        32 => buf.chunks_exact(4).map(|c| (f32::from_be_bytes([c[0], c[1], c[2], c[3]]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8).collect(),
        1 => (0..w * h).map(|i| if buf[i / w * row + i % w / 8] >> (7 - i % w % 8) & 1 == 1 { 0 } else { 255 }).collect(),
        _ => return Err(tr("Desteklenmeyen PSD derinliği", "Unsupported PSD depth").into()),
    })
}
struct Layer {
    rect: [i32; 4], // üst, sol, alt, sağ
    ch: Vec<(i16, usize)>,
    name: String,
    group: bool,
}
/// Katman listesini okur; ilk kanal verisinin başladığı konumu ve birleşik alfayı döndürür.
fn psd_layers(r: &mut Rd, big: bool, layers: &mut Vec<Layer>) -> Res<(usize, bool)> {
    if r.len(big)? == 0 {
        return Ok((0, false));
    }
    let cnt = r.u16()? as i16;
    for _ in 0..cnt.unsigned_abs() {
        let rect = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
        let nc = r.u16()?;
        let mut ch = vec![];
        for _ in 0..nc {
            ch.push((r.u16()? as i16, r.len(big)?));
        }
        r.take(12)?;
        let end = r.u32()? as usize + r.1;
        for _ in 0..2 {
            let m = r.u32()? as usize;
            r.take(m)?;
        }
        let nl = r.u8()? as usize;
        let mut name = String::from_utf8_lossy(r.take(nl)?).into_owned();
        r.take((4 - (nl + 1) % 4) % 4)?;
        let mut group = false;
        while r.1 + 12 <= end {
            r.take(4)?;
            let key = r.take(4)?;
            let long = big && matches!(key, b"LMsk" | b"Lr16" | b"Lr32" | b"Layr" | b"Mt16" | b"Mt32" | b"Mtrn" | b"Alph" | b"FMsk" | b"lnk2" | b"FEid" | b"FXid" | b"PxSD");
            let bl = r.len(long)?;
            let d = r.take(bl)?;
            if key == b"luni" && d.len() >= 4 {
                let u: Vec<u16> = d[4..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                name = String::from_utf16_lossy(&u);
            } else if key == b"lsct" {
                group = true;
            }
        }
        r.1 = end;
        layers.push(Layer { rect, ch, name, group });
    }
    Ok((r.1, cnt < 0))
}
/// Görüntü kaynakları bölümündeki renk profili (1039).
fn psd_icc(b: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    while b.get(i..i + 4)? == b"8BIM" {
        let id = u16::from_be_bytes(b.get(i + 4..i + 6)?.try_into().ok()?);
        let name = *b.get(i + 6)? as usize + 1;
        let at = i + 6 + name + name % 2;
        let n = be32(b, at)?;
        let d = b.get(at + 4..(at + 4).checked_add(n)?)?;
        if id == 1039 {
            return Some(d.to_vec());
        }
        i = at + 4 + n + n % 2;
    }
    None
}
fn psd(rq: &Req, b: &[u8], info: &mut Info) -> Res<Pix> {
    let mut r = Rd(b, 4);
    let big = r.u16()? == 2;
    r.take(6)?;
    let nch = r.u16()? as usize;
    let (h, w) = (r.u32()? as usize, r.u32()? as usize);
    let depth = r.u16()?;
    let mode = r.u16()?;
    if w == 0 || h == 0 || w > 300_000 || h > 300_000 || nch == 0 || nch > 56 {
        return Err(tr("PSD başlığı geçersiz", "Invalid PSD header").into());
    }
    let n = r.u32()? as usize;
    let pal = r.take(n)?;
    let n = r.u32()? as usize;
    let icc = psd_icc(r.take(n)?).filter(|p| foreign(p));
    let lm = r.len(big)?;
    let lm_end = r.1.checked_add(lm).ok_or(tr("PSD eksik", "The PSD is incomplete"))?;
    let mut layers = vec![];
    let (mut chan_at, mut merged_alpha) = (0, false);
    if lm > 0 {
        match psd_layers(&mut r, big, &mut layers) {
            Ok(v) => (chan_at, merged_alpha) = v,
            Err(_) => layers.clear(),
        }
    }
    info.layers = layers.iter().filter(|l| !l.group).map(|l| l.name.clone()).collect();
    const M: [&str; 10] = ["Bit eşlem", "Gri", "Dizinli", "RGB", "CMYK", "", "", "Çok kanallı", "Çift ton", "Lab"];
    info.facts = vec![(tr("Renk modu", "Color mode").into(), format!("{}, {depth} bit", crate::dil::late(M.get(mode as usize).unwrap_or(&"")))), (tr("Katman sayısı", "Layer count").into(), info.layers.len().to_string())];
    info.nat = (w as u32, h as u32);
    info.full = true;

    let icc = match (mode, icc) {
        // Profilsiz CMYK için basımda en yaygın olanı; yalın çevirme renkleri çiğ gösterir.
        (4, None) => std::env::var_os("SystemRoot").and_then(|r| std::fs::read(Path::new(&r).join("System32/spool/drivers/color/RSWOP.icm")).ok()),
        (_, p) => p,
    };
    if let Some(p) = &icc {
        info.facts.push((tr("Renk profili", "Color profile").into(), icc_name(p).unwrap_or_else(|| tr("Gömülü ICC", "Embedded ICC").into())));
    }
    // Kanallar profile göre sRGB'ye çevrilir; sonuç kırmızı, yeşil, mavi kanallarıdır.
    let managed = |c: [Option<&Vec<u8>>; 4], w: usize, h: usize| -> Option<Vec<Vec<u8>>> {
        let icc = icc.as_ref()?;
        let mut d = zeroed(area(w as u32, h as u32, 4)).ok()?;
        let get = |k: usize| c[k].map(|v| &v[..]);
        let fmt = match mode {
            3 => {
                let (r, g, b) = (get(0)?, get(1)?, get(2)?);
                d.chunks_exact_mut(4).enumerate().for_each(|(i, o)| o.copy_from_slice(&[b[i], g[i], r[i], 255]));
                GUID_WICPixelFormat32bppBGRA
            }
            4 => {
                let v = [get(0)?, get(1)?, get(2)?, get(3)?];
                d.chunks_exact_mut(4).enumerate().for_each(|(i, o)| (0..4).for_each(|k| o[k] = 255 - v[k][i])); // PSD mürekkebi ters saklar
                GUID_WICPixelFormat32bppCMYK
            }
            _ => return None,
        };
        let o = to_srgb(w as u32, h as u32, &d, &fmt, icc)?;
        Some([2, 1, 0].iter().map(|k| o.iter().skip(*k).step_by(4).copied().collect()).collect())
    };
    let to_rgb = |c: &[Option<u8>; 4]| -> [u8; 3] {
        let g = |i: usize| c[i].or(c[0]).unwrap_or(0);
        match mode {
            3 => [g(0), g(1), g(2)],
            4 => {
                let k = c[3].unwrap_or(255) as u32;
                [0, 1, 2].map(|i| (c[i].unwrap_or(255) as u32 * k / 255) as u8)
            }
            2 if pal.len() >= 768 => {
                let i = g(0) as usize;
                [pal[i], pal[256 + i], pal[512 + i]]
            }
            _ => [g(0); 3],
        }
    };
    let mut out = zeroed(area(w as u32, h as u32, 4))?;
    if let Some(want) = rq.layer {
        let li = layers.iter().enumerate().filter(|(_, l)| !l.group).nth(want).ok_or(tr("Katman yok", "No layers"))?.0;
        let mut at = chan_at + layers[..li].iter().flat_map(|l| l.ch.iter().map(|c| c.1)).sum::<usize>();
        let l = &layers[li];
        let (lt, ll) = (l.rect[0] as i64, l.rect[1] as i64);
        let (lh, lw) = ((l.rect[2] as i64 - lt).max(0) as usize, (l.rect[3] as i64 - ll).max(0) as usize);
        let mut pl: [Option<Vec<u8>>; 4] = [None, None, None, None];
        let mut al = None;
        for (id, len) in &l.ch {
            let mut c = Rd(b, at);
            at += len;
            if lw * lh == 0 || *id < -1 || *id > 3 || *len < 2 {
                continue;
            }
            let comp = c.u16()?;
            let p = psd_plane(&mut c, comp, lw, lh, depth, big, None)?;
            if *id == -1 {
                al = Some(p)
            } else {
                pl[*id as usize] = Some(p)
            }
        }
        let rgb = if lw * lh > 0 { managed([0, 1, 2, 3].map(|k| pl[k].as_ref()), lw, lh) } else { None };
        for y in 0..lh {
            let dy = lt + y as i64;
            if dy < 0 || dy >= h as i64 {
                continue;
            }
            for x in 0..lw {
                let dx = ll + x as i64;
                if dx < 0 || dx >= w as i64 {
                    continue;
                }
                let i = y * lw + x;
                let a = al.as_ref().map_or(255, |p| p[i]) as u32;
                let c = match &rgb {
                    Some(v) => [v[0][i], v[1][i], v[2][i]],
                    None => to_rgb(&[0, 1, 2, 3].map(|k| pl[k].as_ref().map(|p| p[i]))),
                };
                let o = (dy as usize * w + dx as usize) * 4;
                for k in 0..3 {
                    out[o + k] = (c[2 - k] as u32 * a / 255) as u8;
                }
                out[o + 3] = a as u8;
            }
        }
        return Ok(Pix { w: w as u32, h: h as u32, data: out, opaque: false });
    }
    if mode == 9 || mode == 7 {
        return Err("FFmpeg çözecek".into());
    }
    r.1 = lm_end;
    let comp = r.u16()?;
    let counts: Option<Vec<usize>> = if comp == 1 { Some((0..nch * h).map(|_| r.count(big)).collect::<Res<_>>()?) } else { None };
    let base = match mode {
        3 => 3,
        4 => 4,
        _ => 1,
    };
    sinir::room(area((w * h) as u64, base as u64 + 4, 1))?;
    let mut planes = vec![];
    for c in 0..nch.min(base + merged_alpha as usize) {
        planes.push(psd_plane(&mut r, comp, w, h, depth, big, counts.as_ref().map(|v| &v[c * h..(c + 1) * h]))?);
    }
    if planes.len() < base {
        return Err(tr("PSD kanalları eksik", "PSD channels are missing").into());
    }
    let rgb = managed([0, 1, 2, 3].map(|k| planes.get(k).filter(|_| k < base)), w, h);
    let alpha = planes.get(base);
    par_rows(&mut out, w * 4, |y, row| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let i = y * w + x;
            let mut v = [None; 4];
            for k in 0..base {
                v[k] = Some(planes[k][i]);
            }
            let c = match &rgb {
                Some(v) => [v[0][i], v[1][i], v[2][i]],
                None => to_rgb(&v),
            };
            let a = alpha.map_or(255, |p| p[i]);
            for k in 0..3 {
                // Birleşik görüntü beyaz zemine karıştırılmış saklanır; zemini geri çıkar.
                d[k] = (c[2 - k] as i32 + a as i32 - 255).max(0) as u8;
            }
            d[3] = a;
        }
    });
    let mut p = Pix { w: w as u32, h: h as u32, data: out, opaque: false };
    finish_alpha(&mut p, false);
    Ok(p)
}

// ---------------------------------------------------------------- Animasyon

/// Kareleri çözmeden sayar: blok uzunlukları izlenir, ikinci kare görülünce durur.
fn gif_animated(b: &[u8]) -> bool {
    let run = || -> Option<bool> {
        let table = |f: u8| if f & 0x80 != 0 { 3usize << ((f & 7) + 1) } else { 0 };
        let (mut i, mut n) = (13 + table(*b.get(10)?), 0);
        loop {
            match *b.get(i)? {
                0x21 => i += 2,
                0x2C => {
                    n += 1;
                    if n == 2 {
                        return Some(true);
                    }
                    i += 11 + table(*b.get(i + 9)?);
                }
                _ => return Some(false),
            }
            loop {
                let l = *b.get(i)? as usize;
                i += 1 + l;
                if l == 0 {
                    break;
                }
            }
        }
    };
    run().unwrap_or(false)
}
fn png_animated(b: &[u8]) -> bool {
    let mut i = 8;
    while let Some(h) = b.get(i..i + 8) {
        match &h[4..8] {
            b"acTL" => return true,
            b"IDAT" => return false,
            _ => i += 12 + be32(h, 0).unwrap_or(0),
        }
    }
    false
}
/// Kareleri çözüldükçe verir; `sink` false dönerse durur.
pub fn frames(path: &Path, mut sink: impl FnMut(Pix, u32) -> bool) -> Res<()> {
    use image::AnimationDecoder;
    let b = read_file(path)?;
    let c = Cursor::new(&b[..]);
    // Kare, önceki kare ve gösterim kopyası için yer olmalı.
    fn fits<D: image::ImageDecoder>(d: D) -> Res<D> {
        let (w, h) = d.dimensions();
        sinir::room(area(w, h, 16)).map(|_| d)
    }
    let it = match sniff(&b, kind_at(path)) {
        Kind::Gif => fits(image::codecs::gif::GifDecoder::new(c).map_err(es)?)?.into_frames(),
        Kind::Webp => fits(image::codecs::webp::WebPDecoder::new(c).map_err(es)?)?.into_frames(),
        Kind::Png => fits(image::codecs::png::PngDecoder::new(c).map_err(es)?)?.apng().map_err(es)?.into_frames(),
        Kind::Jxl => {
            let im = jxl_open(&b)?;
            let tick = im.image_header().metadata.animation.as_ref().map(|a| 1000.0 * a.tps_denominator as f64 / a.tps_numerator.max(1) as f64).unwrap_or(100.0);
            for i in 0..im.num_loaded_keyframes() {
                let r = im.render_frame(i).map_err(es)?;
                if !sink(jxl_pix(&r)?, (r.duration() as f64 * tick) as u32) {
                    break;
                }
            }
            return Ok(());
        }
        _ => return Err(tr("Animasyon değil", "Not an animation").into()),
    };
    for f in it {
        let f = f.map_err(es)?;
        let (n, d) = f.delay().numer_denom_ms();
        let ms = n / d.max(1);
        let im = f.into_buffer();
        let (w, h) = im.dimensions();
        // Tarayıcılarla aynı kural: 10 ms ve altı 100 ms sayılır.
        if !sink(from_rgba(w, h, im.into_raw(), false), if ms <= 10 { 100 } else { ms }) {
            break;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Küçük resim

/// Önce Windows'un hazır küçük resim önbelleğine bakar; yoksa kendi çözücümüz üretir.
pub fn thumb(path: &Path, size: u32) -> Res<Pix> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Shell::*;
    let k = kind_at(path);
    let _ = wic(); // COM bu iş parçacığında açık olsun
    let own = matches!(k, Kind::Svg | Kind::Psd | Kind::Hdr | Kind::Jxl | Kind::Ico | Kind::Pdf | Kind::Comic | Kind::Paint | Kind::Xcf | Kind::Meta);
    // Gömülü kapak, Windows'un küçük resminden hem daha keskin hem daha güvenilir.
    if let Some(p) = (k == Kind::Audio).then(|| crate::audio::cover(path)).flatten().and_then(|b| from_memory(&b, size).ok()) {
        return Ok(p);
    }
    let shell = || -> windows::core::Result<Pix> {
        unsafe {
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(pcw(&wpath(path)), None)?;
            let bmp = f.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)?;
            let mut bm = BITMAP::default();
            GetObjectW(bmp, size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
            let (w, h) = (bm.bmWidth.max(1), bm.bmHeight.abs().max(1));
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut data = vec![0u8; w as usize * h as usize * 4];
            let dc = GetDC(None);
            let n = GetDIBits(dc, bmp, 0, h as u32, Some(data.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            let _ = DeleteObject(bmp);
            if n == 0 {
                return Err(windows::core::Error::from_win32());
            }
            let any_a = data.chunks_exact(4).any(|c| c[3] != 0);
            let mut p = Pix { w: w as u32, h: h as u32, data, opaque: !any_a };
            finish_alpha(&mut p, false);
            Ok(p)
        }
    };
    let p = if own { Err(String::new()) } else { shell().map_err(es) };
    let p = p.or_else(|_| {
        if k.is_image() {
            decode(&Req { max: Some((size, size)), ..Req::full(path) }).map(|o| Arc::try_unwrap(o.pix).unwrap_or_else(|a| shrink(&a, a.w, a.h)))
        } else if k == Kind::Video {
            crate::mpv::decode_still(path)
        } else {
            Err(tr("Küçük resim yok", "No thumbnail").into())
        }
    })?;
    if p.w > size * 2 || p.h > size * 2 {
        let (w, h) = fit((p.w, p.h), (size, size));
        return Ok(shrink(&p, w, h));
    }
    Ok(p)
}
/// 0-1 aralığında ölçeklenmiş R, G, B histogramı.
pub fn histogram(p: &Pix) -> Box<[[f32; 256]; 3]> {
    let mut h = Box::new([[0f32; 256]; 3]);
    let step = (p.data.len() / 4 / 400_000).max(1) * 4;
    for i in (0..p.data.len()).step_by(step) {
        for k in 0..3 {
            h[k][p.data[i + 2 - k] as usize] += 1.0;
        }
    }
    // Uçlardaki yığılma grafiğin geri kalanını ezmesin.
    let mut v: Vec<f32> = h.iter().flat_map(|c| c[2..254].iter().copied()).collect();
    v.sort_by(|a, b| b.total_cmp(a));
    let top = v[6].max(1.0);
    h.iter_mut().flatten().for_each(|c| *c = (*c / top).min(1.0).sqrt());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn svg_cannot_reach_outside() {
        let d = std::env::temp_dir().join(format!("better-svg-{}", std::process::id()));
        std::fs::create_dir_all(d.join("alt")).unwrap();
        std::fs::write(d.join("alt/a b.png"), "x").unwrap();
        for s in ["\\\\sunucu\\p\\x.png", "//sunucu/p/x.png", "file://sunucu/x.png", "C:\\Windows\\win.ini", "/Windows/win.ini", "../a.png", "alt/../../a.png", "%5C%5Csunucu%5Cx.png", "%2e%2e/x.png", "\\\\?\\C:\\x", "yok.png", "http://a/b.png"] {
            assert_eq!(href_inside(s, &d), None, "{s}");
        }
        assert_eq!(href_inside("alt/a%20b.png#x", &d), Some(d.join("alt").join("a b.png")));
        assert_eq!(href_inside("./alt/a b.png", &d), Some(d.join("alt").join("a b.png")));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Aynı kural çizimin kendisinde: yalnızca SVG'nin yanındaki resim görünür.
    #[test]
    fn drawn_svg_shows_only_its_own_images() {
        let d = std::env::temp_dir().join(format!("better-svgciz-{}", std::process::id()));
        std::fs::create_dir_all(d.join("ic")).unwrap();
        let red = Pix { w: 4, h: 4, data: [0, 0, 255, 255].repeat(16), opaque: true };
        let png = crate::export::encode(&red, crate::export::Fmt::Png, 1.0).unwrap();
        std::fs::write(d.join("dis.png"), &png).unwrap();
        std::fs::write(d.join("ic/yakin.png"), &png).unwrap();
        let abs = d.join("dis.png").to_string_lossy().replace('\\', "/");
        let draw = |href: &str| {
            let s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{href}"/></svg>"#);
            let p = d.join("ic/a.svg");
            std::fs::write(&p, s).unwrap();
            decode(&Req::full(&p)).unwrap().pix.data[4 * 5..4 * 5 + 4].to_vec()
        };
        assert_eq!(draw("yakin.png"), [0, 0, 255, 255]);
        for h in ["../dis.png", abs.as_str(), &format!("file:///{abs}"), "%2e%2e/dis.png", "..\\dis.png"] {
            assert_eq!(draw(h), [0; 4], "{h}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Başlığında dev boyut yazan küçük dosya bellek ayırmadan reddedilir; önceden yükleme ağır resmi erteler.
    #[test]
    fn decoding_obeys_the_limits() {
        let d = std::env::temp_dir().join(format!("better-sinir-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let open = |n: &str, b: &[u8]| {
            std::fs::write(d.join(n), b).unwrap();
            decode(&Req::full(&d.join(n))).map(|o| (o.pix.w, o.pix.h))
        };
        let part = |t: &[u8], b: &[u8]| {
            let body = [t, b].concat();
            let mut c = flate2::Crc::new();
            c.update(&body);
            [&(b.len() as u32).to_be_bytes()[..], &body, &c.sum().to_be_bytes()].concat()
        };
        let png = |w: u32, h: u32| [b"\x89PNG\r\n\x1a\n".to_vec(), part(b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat()), part(b"IDAT", &[0x78, 0x9c, 3, 0, 0, 0, 0, 1]), part(b"IEND", b"")].concat();
        let bmp = |w: i32, h: i32| [&b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0"[..], &w.to_le_bytes(), &h.to_le_bytes(), &[1, 0, 32, 0], &[0; 24]].concat();
        assert_eq!(open("a.png", &png(300_000, 300_000)).unwrap_err(), sinir::BIG);
        assert!(open("a.bmp", &bmp(300_000, 300_000)).is_err()); // Windows'un çözücüsü başlığı kendisi reddeder
        assert_eq!(sinir::ahead(true, || open("b.png", &png(30_000, 30_000))).unwrap_err(), sinir::LATER);
        // Küçültülerek açılan dev resim: sonuç küçük olsa da çözme belleği baştan sorulur
        std::fs::write(d.join("d.png"), png(20_000, 20_000)).unwrap();
        let tiny = Req { max: Some((100, 100)), ..Req::full(&d.join("d.png")) };
        assert_eq!(sinir::with_free(100 << 20, || decode(&tiny)).err().unwrap(), sinir::BIG);
        let small = crate::export::encode(&Pix { w: 4, h: 4, data: vec![255; 64], opaque: true }, crate::export::Fmt::Png, 1.0).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        assert_eq!(sinir::with(&stop, || open("c.png", &small)), Ok((4, 4)));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(sinir::with(&stop, || open("c.png", &small)).unwrap_err(), sinir::GONE);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Kırmızı ile yeşili yer değiştirmiş, gamma 2.2 bir ekran profili.
    fn swapped_icc() -> Vec<u8> {
        let s15 = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
        let xyz = |a: [f64; 3]| [b"XYZ \0\0\0\0".to_vec(), a.iter().flat_map(|v| s15(*v)).collect()].concat();
        let curve = [&b"curv\0\0\0\0\0\0\0\x01\x02\x33\0\0"[..]].concat();
        let desc = [&b"desc\0\0\0\0\0\0\0\x05Test\0"[..], &[0; 78 + 1]].concat();
        let tags: [(&[u8; 4], Vec<u8>); 9] = [
            (b"cprt", b"text\0\0\0\0yok\0".to_vec()),
            (b"desc", desc), (b"wtpt", xyz([0.9642, 1.0, 0.8249])), (b"rXYZ", xyz([0.3851, 0.7169, 0.0971])), (b"gXYZ", xyz([0.4361, 0.2225, 0.0139])),
            (b"bXYZ", xyz([0.1431, 0.0606, 0.7141])), (b"rTRC", curve.clone()), (b"gTRC", curve.clone()), (b"bTRC", curve),
        ];
        let (mut dir, mut body) = ((tags.len() as u32).to_be_bytes().to_vec(), vec![]);
        for (k, d) in &tags {
            dir.extend(*k);
            dir.extend((128 + 4 + 12 * tags.len() as u32 + body.len() as u32).to_be_bytes());
            dir.extend((d.len() as u32).to_be_bytes());
            body.extend(d);
            body.resize(body.len().div_ceil(4) * 4, 0);
        }
        let mut h = vec![0u8; 128];
        h[..4].copy_from_slice(&((128 + dir.len() + body.len()) as u32).to_be_bytes());
        h[8..12].copy_from_slice(&[2, 0x10, 0, 0]);
        h[12..24].copy_from_slice(b"mntrRGB XYZ ");
        h[36..40].copy_from_slice(b"acsp");
        h[68..80].copy_from_slice(&xyz([0.9642, 1.0, 0.8249])[8..]);
        [h, dir, body].concat()
    }
    fn near(c: &[u8], want: [u8; 3]) -> bool {
        c.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 6)
    }
    /// Yedek çözücü de profili ve yönü uygular.
    #[test]
    fn fallback_keeps_colour_and_direction() {
        use image::ImageEncoder;
        // 2×1: solda kırmızı, sağda mavi; yön 3 (baş aşağı)
        let mut b = vec![];
        let mut e = image::codecs::png::PngEncoder::new(&mut b);
        e.set_icc_profile(swapped_icc()).unwrap();
        e.write_image(&[255, 0, 0, 0, 0, 255], 2, 1, image::ExtendedColorType::Rgb8).unwrap();
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x03\0\0\0\0\0\0\0";
        let mut c = [&(exif.len() as u32).to_be_bytes()[..], b"eXIf", exif].concat();
        let mut h = flate2::Crc::new();
        h.update(&c[4..]);
        c.extend(h.sum().to_be_bytes());
        b.splice(33..33, c);
        let p = by_image(&Req::full(Path::new("x.png")), &b).unwrap();
        assert_eq!((p.w, p.h), (2, 1));
        assert!(near(&p.data[0..3], [255, 0, 0]) && near(&p.data[4..7], [0, 255, 0]), "{:?}", p.data);
        // Asıl yol da aynı sonucu vermeli
        let q = decode_bytes(&Req::full(Path::new("x.png")), &b, Kind::Png, false).unwrap().pix;
        assert!(near(&q.data[0..3], [255, 0, 0]) && near(&q.data[4..7], [0, 255, 0]), "{:?}", q.data);
    }
    fn psd_file(mode: u16, planes: &[u8], icc: Option<Vec<u8>>) -> Vec<u8> {
        let n = planes.len() as u16;
        let res = icc.map_or(vec![], |p| [&b"8BIM\x04\x0f\0\0"[..], &(p.len() as u32).to_be_bytes(), &p].concat());
        [&b"8BPS\0\x01\0\0\0\0\0\0"[..], &n.to_be_bytes(), &[0, 0, 0, 1, 0, 0, 0, 1, 0, 8], &mode.to_be_bytes(), &[0; 4], &(res.len() as u32).to_be_bytes(), &res, &[0; 4], &[0, 0], planes].concat()
    }
    #[test]
    fn psd_uses_its_profile() {
        let run = |b: Vec<u8>| decode_bytes(&Req::full(Path::new("x.psd")), &b, Kind::Psd, false).unwrap().pix.data[..3].to_vec();
        assert!(near(&run(psd_file(3, &[255, 0, 0], None)), [0, 0, 255]));
        let c = run(psd_file(3, &[255, 0, 0], Some(swapped_icc())));
        assert!(near(&c, [0, 255, 0]), "{c:?}");
        // CMYK: mürekkepsiz kâğıt beyaza yakın, tam camgöbeği maviye çalan yeşil (yalın hesabın çiğ 0,255,255'i değil)
        let w = run(psd_file(4, &[255; 4], None));
        assert!(w.iter().all(|v| *v > 225), "{w:?}");
        let c = run(psd_file(4, &[0, 255, 255, 255], None));
        assert!(c[0] > 180 && c[2] < 90 && c[1] < 200, "{c:?}");
    }
    #[test]
    fn upside_down_raw_is_noticed() {
        let mut d = vec![255u8; 32 * 32 * 4];
        d[..32 * 10 * 4].fill(20); // koyu şerit üstte
        let good = Pix { w: 32, h: 32, data: d, opaque: true };
        let flat = orient(Pix { w: 32, h: 32, data: good.data.clone(), opaque: true }, 3).unwrap();
        assert!(closer_turned(&flat, &good, 3));
        assert!(!closer_turned(&good, &good, 3));
        // Aynı denetim RAW açılırken: yön etiketi 3 olan TIFF tabanlı dosya, içinde algılayıcı yönünde önizleme.
        let raw_file = |px: &Pix| {
            let j = crate::export::encode(&flat, crate::export::Fmt::Jpeg, 0.95).unwrap();
            let rgb: Vec<u8> = px.data.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]]).collect();
            let e = |t: u16, k: u16, n: u32, v: u32| [&t.to_le_bytes()[..], &k.to_le_bytes(), &n.to_le_bytes(), &v.to_le_bytes()].concat();
            let ifd = 8 + 6 + rgb.len() as u32;
            let tags = [e(256, 4, 1, 32), e(257, 4, 1, 32), e(258, 3, 3, 8), e(259, 3, 1, 1), e(262, 3, 1, 2), e(273, 4, 1, 14), e(274, 3, 1, 3), e(277, 3, 1, 3), e(278, 4, 1, 32), e(279, 4, 1, rgb.len() as u32)];
            [&b"II*\0"[..], &ifd.to_le_bytes(), &[8, 0, 8, 0, 8, 0], &rgb, &(tags.len() as u16).to_le_bytes(), &tags.concat(), &[0; 4], &j].concat()
        };
        for (n, px) in [("çözücü yönü uygulamamış", &flat), ("çözücü yönü uygulamış", &good)] {
            let rq = Req { develop: true, ..Req::full(Path::new("x.dng")) };
            let p = raw(&rq, &raw_file(px), &mut Info::default()).unwrap();
            assert!(p.data[0] < 60 && p.data[p.data.len() - 4] > 200, "{n}: koyu şerit üstte olmalı");
        }
    }
    #[test]
    fn gif_frames() {
        let one = [&b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff"[..], b"\x21\xf9\x04\0\x0a\0\0\0", b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x4c\x01\0"].concat();
        assert!(!gif_animated(&[&one[..], b";"].concat()));
        assert!(gif_animated(&[&one[..], b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x4c\x01\0;"].concat()));
        assert!(!gif_animated(&one[..30]) && !gif_animated(b""));
    }
}
