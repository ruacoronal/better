//! Yazdırma: fotoğraf ve belge sayfaları Windows'un yazdırma penceresiyle, başka programa gerek kalmadan.
use crate::dil::tr;
use crate::decode::{orient, shrink, Pix, Res};
use crate::guvenli::{stopped, STOPPED};
use crate::util::{pcw, wide};
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::*;
use windows::Win32::UI::Controls::Dialogs::*;

/// Seçilen yazıcı ve sayfa aralığı (1'den başlar, uçlar dahil).
pub struct Printer {
    dc: HDC,
    pub from: u32,
    pub to: u32,
    /// Yalnızca sınamada: çıktının yazılacağı dosya.
    file: Option<PathBuf>,
}
// GDI aygıtı iş parçacığına bağlı değildir; aynı anda yalnızca biri kullanır.
unsafe impl Send for Printer {}
impl Drop for Printer {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
        }
    }
}
/// Yazdırma penceresini açar. Vazgeçilirse `None`.
pub fn choose(h: HWND, pages: u32) -> Option<Printer> {
    if crate::util::hidden() {
        // Sınama kipinde pencere açılmaz: yazıcı ve dosya ortam değişkenlerinden gelir.
        let name = std::env::var("BETTER_YAZICI").ok()?;
        let dc = unsafe { CreateDCW(PCWSTR::null(), pcw(&wide(&name)), PCWSTR::null(), None) };
        return (!dc.is_invalid()).then(|| Printer { dc, from: 1, to: pages, file: std::env::var_os("BETTER_SEC").map(PathBuf::from) });
    }
    unsafe {
        let n = pages.clamp(1, 65535) as u16;
        let mut d = PRINTDLGW {
            lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
            hwndOwner: h,
            Flags: PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | if n == 1 { PD_NOPAGENUMS } else { PRINTDLGEX_FLAGS(0) },
            nFromPage: 1,
            nToPage: n,
            nMinPage: 1,
            nMaxPage: n,
            nCopies: 1,
            ..Default::default()
        };
        let ok = PrintDlgW(&mut d).as_bool();
        let (part, a, b) = (d.Flags.0 & PD_PAGENUMS.0 != 0, d.nFromPage as u32, d.nToPage as u32);
        for g in [d.hDevMode, d.hDevNames] {
            if !g.is_invalid() {
                let _ = GlobalFree(g);
            }
        }
        if !ok || d.hDC.is_invalid() {
            return None;
        }
        let (from, to) = if part { (a.min(b).max(1), a.max(b).min(pages)) } else { (1, pages) };
        Some(Printer { dc: d.hDC, from, to, file: None })
    }
}
/// Görüntünün kâğıttaki yeri: (döndürülecek mi, x, y, en, boy). Küçük görüntü 72 noktadan seyrek basılmaz.
fn place(img: (u32, u32), page: (i32, i32), dpi: i32) -> (bool, i32, i32, i32, i32) {
    let turn = (img.0 > img.1) != (page.0 > page.1) && img.0 != img.1;
    let (w, h) = if turn { (img.1, img.0) } else { img };
    let k = (page.0 as f32 / w as f32).min(page.1 as f32 / h as f32).min(dpi as f32 / 72.0);
    let (pw, ph) = (((w as f32 * k).round() as i32).clamp(1, page.0), ((h as f32 * k).round() as i32).clamp(1, page.1));
    (turn, (page.0 - pw) / 2, (page.1 - ph) / 2, pw, ph)
}
/// Sayfaları sırayla üretip yazıcıya yollar; `page` sayfa numarasını ve en uygun uzun kenarı alır.
pub fn run(p: &Printer, title: &str, page: impl Fn(u32, u32) -> Res<Pix>, prog: impl Fn(f32)) -> Res<()> {
    unsafe {
        let cap = |i| GetDeviceCaps(p.dc, i);
        let (paper, dpi) = ((cap(HORZRES), cap(VERTRES)), cap(LOGPIXELSX).max(72));
        if paper.0 <= 0 || paper.1 <= 0 {
            return Err(tr("Yazıcı yanıt vermiyor", "The printer isn't responding").into());
        }
        // 300 noktadan sıkısı gözle seçilmez, belleği ve kuyruğu boşuna doldurur.
        let lim = |v: i32| (v as f32 * (300.0 / dpi as f32).min(1.0)).round().max(1.0) as u32;
        let (t, f) = (wide(title), p.file.as_ref().map(|f| crate::util::wpath(f)));
        let di = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: pcw(&t), lpszOutput: f.as_ref().map_or(PCWSTR::null(), |f| pcw(f)), ..Default::default() };
        if StartDocW(p.dc, &di) <= 0 {
            return Err(tr("Yazdırma başlatılamadı; yazıcının bağlı olduğunu denetleyin", "Printing couldn't be started; check that the printer is connected").into());
        }
        let n = p.to + 1 - p.from;
        let all = || -> Res<()> {
            for i in p.from..=p.to {
                if stopped() {
                    return Err(STOPPED.into());
                }
                let img = page(i - 1, lim(paper.0.max(paper.1)))?;
                let (turn, x, y, w, h) = place((img.w, img.h), paper, dpi);
                let img = if turn { orient(img, 8)? } else { img };
                let (tw, th) = (lim(w), lim(h));
                let img = if img.w > tw { shrink(&img, tw, th) } else { img };
                // Yazıcı sürücülerinin hepsinin tanıdığı biçim: alttan üste 24 bit, saydamlık beyaza oturur.
                let row = (img.w as usize * 3).div_ceil(4) * 4;
                let mut d = vec![0u8; row * img.h as usize];
                for (r, o) in img.data.chunks_exact(img.w as usize * 4).rev().zip(d.chunks_exact_mut(row)) {
                    for (c, o) in r.chunks_exact(4).zip(o.chunks_exact_mut(3)) {
                        let k = 255 - c[3];
                        (o[0], o[1], o[2]) = (c[0].saturating_add(k), c[1].saturating_add(k), c[2].saturating_add(k));
                    }
                }
                let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: img.w as i32, biHeight: img.h as i32, biPlanes: 1, biBitCount: 24, ..Default::default() }, ..Default::default() };
                if StartPage(p.dc) <= 0 {
                    return Err(tr("Yazıcı sayfayı kabul etmedi", "The printer didn't accept the page").into());
                }
                SetStretchBltMode(p.dc, HALFTONE);
                let _ = SetBrushOrgEx(p.dc, 0, 0, None);
                let ok = StretchDIBits(p.dc, x, y, w, h, 0, 0, img.w as i32, img.h as i32, Some(d.as_ptr() as *const _), &bi, DIB_RGB_COLORS, SRCCOPY) != 0;
                if EndPage(p.dc) <= 0 || !ok {
                    return Err(tr("Sayfa yazıcıya gönderilemedi", "The page couldn't be sent to the printer").into());
                }
                prog((i + 1 - p.from) as f32 / n as f32);
            }
            Ok(())
        };
        let r = all();
        if r.is_err() {
            AbortDoc(p.dc);
        } else if EndDoc(p.dc) <= 0 {
            return Err(tr("Yazdırma tamamlanamadı", "Printing couldn't be completed").into());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn placement() {
        use super::place;
        // Yatay fotoğraf dik kâğıda çevrilip sığdırılır
        assert_eq!(place((6000, 4000), (2480, 3508), 300), (true, 70, 0, 2339, 3508));
        // Küçük simge kâğıdı kaplamaz
        let (t, x, y, w, h) = place((32, 32), (2480, 3508), 300);
        assert!(!t && w == h && w < 140 && x > 1000 && y > 1600);
        assert_eq!(place((1240, 1754), (2480, 3508), 300), (false, 0, 0, 2480, 3508));
    }
}
