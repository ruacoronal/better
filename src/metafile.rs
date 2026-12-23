//! EMF, WMF ve EPS önizlemesi. Windows'un GDI+ çizicisi kullanılır; istenen boyda yeniden çizilir.
use crate::dil::tr;
use crate::decode::{Info, Out, Pix, Req, Res};
use crate::sinir::{area, check, zeroed};
use std::sync::{Arc, OnceLock};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::DataExchange::SetWinMetaFileBits;
use windows::Win32::UI::Shell::SHCreateMemStream;

fn start() -> bool {
    static S: OnceLock<bool> = OnceLock::new();
    *S.get_or_init(|| unsafe {
        let (mut t, i) = (0, GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() });
        GdiplusStartup(&mut t, &i, std::ptr::null_mut()).0 == 0
    })
}
struct Im(*mut GpImage);
impl Drop for Im {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0) };
    }
}
fn load(b: &[u8]) -> Option<Im> {
    unsafe {
        let s = SHCreateMemStream(Some(b))?;
        let mut i = std::ptr::null_mut();
        (GdipLoadImageFromStream(&s, &mut i).0 == 0 && !i.is_null()).then_some(Im(i))
    }
}
/// Başlıksız eski WMF'yi GDI+ açmaz; önce EMF'ye çevrilir.
fn from_bare_wmf(b: &[u8]) -> Option<Im> {
    unsafe {
        let h = SetWinMetaFileBits(b, None, None);
        if h.is_invalid() {
            return None;
        }
        let n = GetEnhMetaFileBits(h, None);
        let mut v = vec![0u8; n as usize];
        let ok = GetEnhMetaFileBits(h, Some(&mut v)) == n;
        let _ = DeleteEnhMetaFile(h);
        if ok { load(&v) } else { None }
    }
}
/// EPS'in içindeki hazır önizleme: (WMF mi, veri).
pub fn eps_preview(b: &[u8]) -> Option<(bool, &[u8])> {
    if !b.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6]) {
        return None;
    }
    let at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let cut = |o: usize| -> Option<&[u8]> {
        let (s, l) = (at(o)?, at(o + 4)?);
        b.get(s..s.checked_add(l)?).filter(|v| v.len() > 16)
    };
    cut(20).map(|v| (false, v)).or_else(|| cut(12).map(|v| (true, v)))
}
pub fn decode(rq: &Req, b: &[u8]) -> Res<Out> {
    const BAD: &str = "Bu metafile dosyası bozuk, açılamadı.";
    if !start() {
        return Err(crate::dil::late(BAD).into());
    }
    let im = load(b).or_else(|| from_bare_wmf(b)).ok_or(crate::dil::late(BAD))?;
    check()?;
    unsafe {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(im.0, &mut w);
        GdipGetImageHeight(im.0, &mut h);
        if w == 0 || h == 0 {
            return Err(crate::dil::late(BAD).into());
        }
        // Yazıcı çözünürlüğünde kaydedilen çizimler çok büyük boy söyler.
        let long = w.max(h) as f32;
        let q = (4096.0 / long).min(1.0);
        let nat = (((w as f32 * q) as u32).max(1), ((h as f32 * q) as u32).max(1));
        let k = if rq.svg_px > 0 {
            rq.svg_px as f32 / long
        } else if let Some((mw, mh)) = rq.max {
            (mw as f32 / w as f32).min(mh as f32 / h as f32)
        } else {
            q
        };
        let k = k.min(8192.0 / long);
        let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let mut data = zeroed(area(tw, th, 4))?;
        let mut bm = std::ptr::null_mut();
        const PARGB: i32 = 0x000E_200B;
        if GdipCreateBitmapFromScan0(tw as i32, th as i32, tw as i32 * 4, PARGB, Some(data.as_mut_ptr()), &mut bm).0 != 0 {
            return Err(crate::dil::late(BAD).into());
        }
        let bm = Im(bm as *mut GpImage);
        let mut g = std::ptr::null_mut();
        let mut ok = GdipGetImageGraphicsContext(bm.0, &mut g).0 == 0;
        if ok {
            GdipGraphicsClear(g, 0xFFFF_FFFF);
            GdipSetSmoothingMode(g, SmoothingMode(4));
            GdipSetInterpolationMode(g, InterpolationMode(7));
            ok = GdipDrawImageRectI(g, im.0, 0, 0, tw as i32, th as i32).0 == 0;
            GdipFlush(g, FlushIntention(1));
            GdipDeleteGraphics(g);
        }
        drop(bm);
        if !ok {
            return Err(crate::dil::late(BAD).into());
        }
        data.chunks_exact_mut(4).for_each(|c| c[3] = 255);
        let info = Info { nat, pages: 1, facts: vec![(tr("Tür", "Type").into(), tr("Vektör, her boyutta net", "Vector, sharp at any size").into())], ..Default::default() };
        Result::Ok(Out { pix: Arc::new(Pix { w: tw, h: th, data, opaque: true }), hdr: None, info })
    }
}
