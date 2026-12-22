//! Görüntü çözme. Öncelik hız: JPEG ekran boyutunda ön çözülür, RAW dosyalarda gömülü
//! önizleme kullanılır, tam çözünürlük yalnızca gerektiğinde hazırlanır.
//! Sıra: biçime özel çözücü → WIC → `image` → FFmpeg (libmpv).
use crate::formats::{kind_of, Kind};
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
        Req { page: if kind_of(p) == Kind::Pdf { 0 } else { u32::MAX }, ..Req::full(p) }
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
fn icc_name(p: &[u8]) -> Option<String> {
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
            return Err("Boş görüntü".into());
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
                    facts.push(("Bit derinliği".into(), if ch > 0 { format!("{} bit × {ch} kanal", b / ch) } else { format!("{b} bit (paletli)") }));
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
                            name = icc_name(&b).unwrap_or_else(|| "Gömülü ICC".into());
                            need = !name.to_lowercase().contains("srgb");
                        }
                    } else if ty == WICColorContextExifColorSpace && c.GetExifColorSpace().unwrap_or(1) == 2 {
                        name = "Adobe RGB".into();
                        need = true;
                    }
                    if !name.is_empty() {
                        facts.push(("Renk profili".into(), name));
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
        let mut data = alloc(w, h)?;
        src.CopyPixels(std::ptr::null(), w * 4, &mut data).map_err(es)?;
        let mut pix = Pix { w, h, data, opaque: !alpha };
        finish_alpha(&mut pix, managed && alpha);
        Ok((pix, nat))
    }
}
fn alloc(w: u32, h: u32) -> Res<Vec<u8>> {
    let n = w as u64 * h as u64 * 4;
    if n > 4 << 30 {
        return Err("Görüntü belleğe sığmayacak kadar büyük".into());
    }
    let mut v = Vec::new();
    v.try_reserve_exact(n as usize).map_err(|_| "Yeterli bellek yok".to_string())?;
    v.resize(n as usize, 0);
    Ok(v)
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
pub fn orient(p: Pix, o: u8) -> Pix {
    if !(2..=8).contains(&o) {
        return p;
    }
    let (w, h) = (p.w as usize, p.h as usize);
    let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; p.data.len()];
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
    Pix { w: nw as u32, h: nh as u32, data: out, opaque: p.opaque }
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
            let mut s = [0u32; 4];
            for yy in y0..y1 {
                for c in p.data[(yy * w + x0) * 4..(yy * w + x1) * 4].chunks_exact(4) {
                    for k in 0..4 {
                        s[k] += c[k] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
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
        std::io::ErrorKind::NotFound => "Dosya bulunamadı".into(),
        std::io::ErrorKind::PermissionDenied => "Bu dosyayı okuma izniniz yok".into(),
        _ => format!("Dosya okunamadı: {e}"),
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
    if kind_of(&rq.path) == Kind::Pdf {
        return crate::pdf::decode(rq);
    }
    let bytes = read_file(&rq.path)?;
    if bytes.is_empty() {
        return Err("Dosya boş".into());
    }
    let kind = sniff(&bytes, kind_of(&rq.path));
    let mut info = Info { pages: 1, ..Default::default() };
    let ext = ext_of(&rq.path);
    let by_ext = matches!(ext.as_str(), "tga" | "icb" | "vda" | "qoi" | "pnm" | "pbm" | "pgm" | "ppm" | "pam" | "ff");
    let first = match kind {
        Kind::Svg => return svg(rq, &bytes),
        Kind::Hdr => return hdr(rq, &bytes),
        Kind::Raw => raw(rq, &bytes, &mut info),
        Kind::Psd => psd(rq, &bytes, &mut info),
        Kind::Jxl => jxl(&bytes, &mut info),
        Kind::Other if by_ext => by_image(rq, &bytes),
        _ => wic_any(rq, &bytes, kind, &mut info),
    };
    let pix = match first {
        Ok(p) => p,
        Err(_) => {
            let keep = std::mem::take(&mut info);
            info.pages = 1;
            by_image(rq, &bytes)
                .or_else(|_| if matches!(kind, Kind::Raw | Kind::Psd | Kind::Other) { wic_any(rq, &bytes, kind, &mut info) } else { Err(String::new()) })
                .or_else(|_| {
                    info = Info { pages: 1, facts: keep.facts, ..Default::default() };
                    crate::mpv::decode_still(&rq.path)
                })
                .map_err(|_| format!("Bu {} dosyası açılamadı. Bozuk ya da desteklenmeyen bir tür olabilir.", ext.to_uppercase()))?
        }
    };
    if info.nat == (0, 0) {
        info.nat = (pix.w, pix.h);
        info.full = true;
    }
    info.animated = match kind {
        Kind::Gif => gif_animated(&bytes),
        Kind::Png => png_animated(&bytes),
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
        Ok(orient(p, o))
    }
}
fn by_image(rq: &Req, bytes: &[u8]) -> Res<Pix> {
    let e = ext_of(&rq.path);
    let fmt = match e.as_str() {
        "icb" | "vda" => Some(image::ImageFormat::Tga),
        "ff" => Some(image::ImageFormat::Farbfeld),
        _ => image::guess_format(bytes).ok().or_else(|| image::ImageFormat::from_extension(&e)),
    };
    let im = image::load_from_memory_with_format(bytes, fmt.ok_or("Bilinmeyen biçim")?).map_err(es)?.into_rgba8();
    let (w, h) = im.dimensions();
    Ok(from_rgba(w, h, im.into_raw(), false))
}

// ---------------------------------------------------------------- JPEG XL

fn jxl_open(bytes: &[u8]) -> Res<jxl_oxide::JxlImage> {
    let mut im = jxl_oxide::JxlImage::builder().read(Cursor::new(bytes)).map_err(es)?;
    im.request_color_encoding(jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Relative));
    Ok(im)
}
fn jxl(bytes: &[u8], info: &mut Info) -> Res<Pix> {
    let im = jxl_open(bytes)?;
    info.animated = im.num_loaded_keyframes() > 1;
    Ok(jxl_pix(&im.render_frame(0).map_err(es)?))
}
fn jxl_pix(r: &jxl_oxide::Render) -> Pix {
    let mut s = r.stream();
    let (w, h, c) = (s.width(), s.height(), s.channels() as usize);
    let mut buf = vec![0u8; w as usize * h as usize * c];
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
    from_rgba(w, h, out, false)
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
                    return Ok(orient(p, o));
                }
            }
        }
    }
    let p = wic_any(&Req { max: None, ..rq.clone() }, bytes, Kind::Raw, info)?;
    // Bazı sürümler yönü uygular, bazıları uygulamaz: en-boy oranından anlaşılır.
    let o = ex.as_ref().map(exif_orient).unwrap_or(1);
    let p = if o >= 5 && p.w > p.h { orient(p, o) } else { p };
    info.nat = (p.w, p.h);
    info.full = true;
    Ok(p)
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
    let t = usvg::Tree::from_data(bytes, &opt, &rs).map_err(|e| format!("SVG okunamadı: {e}"))?;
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
    let mut pm = tiny_skia::Pixmap::new(w, h).ok_or("SVG boyutu geçersiz")?;
    resvg::render(&t, tiny_skia::Transform::from_scale(w as f32 / sw, h as f32 / sh), &mut pm.as_mut());
    let info = Info {
        nat: ((sw.round() as u32).max(1), (sh.round() as u32).max(1)),
        pages: 1,
        facts: vec![("Tür".into(), "Vektör, her boyutta net".into())],
        ..Default::default()
    };
    Ok(Out { pix: Arc::new(from_rgba(w, h, pm.take(), true)), hdr: None, info })
}

// ---------------------------------------------------------------- HDR

fn hdr(rq: &Req, bytes: &[u8]) -> Res<Out> {
    let mut im = image::load_from_memory(bytes).map_err(es)?;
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
        facts: vec![("Bit derinliği".into(), "Kayan nokta (HDR)".into()), ("En parlak değer".into(), crate::util::fmt_num(peak as f64, 2))],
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
        let e = self.1.checked_add(n).filter(|e| *e <= self.0.len()).ok_or("PSD eksik")?;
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
    let total = row.checked_mul(h).filter(|t| *t <= 4 << 30).ok_or("PSD boyutu geçersiz")?;
    let mut buf = vec![0u8; total];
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
                packbits(r.take(c[y])?, &mut buf[y * row..(y + 1) * row]);
            }
        }
        _ => return Err("Desteklenmeyen PSD sıkıştırması".into()),
    }
    Ok(match depth {
        8 => buf,
        16 => buf.chunks_exact(2).map(|c| c[0]).collect(),
        32 => buf.chunks_exact(4).map(|c| (f32::from_be_bytes([c[0], c[1], c[2], c[3]]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8).collect(),
        1 => (0..w * h).map(|i| if buf[i / w * row + i % w / 8] >> (7 - i % w % 8) & 1 == 1 { 0 } else { 255 }).collect(),
        _ => return Err("Desteklenmeyen PSD derinliği".into()),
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
fn psd(rq: &Req, b: &[u8], info: &mut Info) -> Res<Pix> {
    let mut r = Rd(b, 4);
    let big = r.u16()? == 2;
    r.take(6)?;
    let nch = r.u16()? as usize;
    let (h, w) = (r.u32()? as usize, r.u32()? as usize);
    let depth = r.u16()?;
    let mode = r.u16()?;
    if w == 0 || h == 0 || w > 300_000 || h > 300_000 || nch == 0 || nch > 56 {
        return Err("PSD başlığı geçersiz".into());
    }
    let n = r.u32()? as usize;
    let pal = r.take(n)?;
    let n = r.u32()? as usize;
    r.take(n)?;
    let lm = r.len(big)?;
    let lm_end = r.1.checked_add(lm).ok_or("PSD eksik")?;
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
    info.facts = vec![("Renk modu".into(), format!("{}, {depth} bit", M.get(mode as usize).unwrap_or(&""))), ("Katman sayısı".into(), info.layers.len().to_string())];
    info.nat = (w as u32, h as u32);
    info.full = true;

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
    let mut out = alloc(w as u32, h as u32)?;
    if let Some(want) = rq.layer {
        let li = layers.iter().enumerate().filter(|(_, l)| !l.group).nth(want).ok_or("Katman yok")?.0;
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
                let c = to_rgb(&[0, 1, 2, 3].map(|k| pl[k].as_ref().map(|p| p[i])));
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
    let mut planes = vec![];
    for c in 0..nch.min(base + merged_alpha as usize) {
        planes.push(psd_plane(&mut r, comp, w, h, depth, big, counts.as_ref().map(|v| &v[c * h..(c + 1) * h]))?);
    }
    if planes.len() < base {
        return Err("PSD kanalları eksik".into());
    }
    let alpha = planes.get(base);
    par_rows(&mut out, w * 4, |y, row| {
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let i = y * w + x;
            let mut v = [None; 4];
            for k in 0..base {
                v[k] = Some(planes[k][i]);
            }
            let c = to_rgb(&v);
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

fn gif_animated(b: &[u8]) -> bool {
    use image::AnimationDecoder;
    image::codecs::gif::GifDecoder::new(Cursor::new(b)).map(|d| d.into_frames().take(2).filter(|f| f.is_ok()).count() > 1).unwrap_or(false)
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
    let it = match sniff(&b, kind_of(path)) {
        Kind::Gif => image::codecs::gif::GifDecoder::new(c).map_err(es)?.into_frames(),
        Kind::Webp => image::codecs::webp::WebPDecoder::new(c).map_err(es)?.into_frames(),
        Kind::Png => image::codecs::png::PngDecoder::new(c).map_err(es)?.apng().map_err(es)?.into_frames(),
        Kind::Jxl => {
            let im = jxl_open(&b)?;
            let tick = im.image_header().metadata.animation.as_ref().map(|a| 1000.0 * a.tps_denominator as f64 / a.tps_numerator.max(1) as f64).unwrap_or(100.0);
            for i in 0..im.num_loaded_keyframes() {
                let r = im.render_frame(i).map_err(es)?;
                if !sink(jxl_pix(&r), (r.duration() as f64 * tick) as u32) {
                    break;
                }
            }
            return Ok(());
        }
        _ => return Err("Animasyon değil".into()),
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
    let k = kind_of(path);
    let _ = wic(); // COM bu iş parçacığında açık olsun
    let own = matches!(k, Kind::Svg | Kind::Psd | Kind::Hdr | Kind::Jxl | Kind::Ico | Kind::Pdf);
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
            Err("Küçük resim yok".into())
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
