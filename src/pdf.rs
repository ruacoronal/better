//! PDF sayfaları: Windows'un kendi çizicisiyle (Windows.Data.Pdf) istenen boyutta görüntüye çevrilir.
use crate::dil::tr;
use crate::trf;
use crate::decode::{wic, wic_frame, Info, Out, Req, Res};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use windows::core::{Interface, HSTRING};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Graphics::Imaging::{CLSID_WICBmpEncoder, WICDecodeMetadataCacheOnDemand};
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;

pub const NEED: &str = "Bu PDF parola korumalı.";
pub const WRONG: &str = "Parola yanlış. Yeniden deneyin.";
/// Parolalar yalnızca program açıkken bellekte tutulur, diske yazılmaz.
static PASS: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);

struct Open {
    path: PathBuf,
    time: Option<SystemTime>,
    size: u64,
    doc: PdfDocument,
}
/// Son belgeler açık tutulur: her sayfada dosya yeniden okunmaz.
static DOCS: Mutex<Vec<Open>> = Mutex::new(Vec::new());

pub fn set_password(p: &Path, s: &str) {
    PASS.lock().unwrap().get_or_insert_with(HashMap::new).insert(p.into(), s.into());
}
pub fn locked(e: &str) -> bool {
    e == NEED || e == WRONG
}
fn doc(p: &Path) -> Res<PdfDocument> {
    let m = std::fs::metadata(p).ok();
    let (time, size) = (m.as_ref().and_then(|m| m.modified().ok()), m.as_ref().map_or(0, |m| m.len()));
    // Kilit yükleme boyunca tutulur: aynı belge iki iş parçacığında birden açılmaz.
    let mut g = DOCS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(o) = g.iter().find(|o| o.path == p && o.time == time && o.size == size) {
        return Ok(o.doc.clone());
    }
    let bytes = crate::decode::read_file(p)?;
    if !bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Err(if crate::util::ext_of(p) == "ai" { tr("Bu Illustrator dosyası PDF uyumlu kaydedilmemiş.", "This Illustrator file wasn't saved with PDF compatibility.") } else { tr("Bu dosya geçerli bir PDF değil.", "This file isn't a valid PDF.") }.into());
    }
    let pass = PASS.lock().unwrap().as_ref().and_then(|m| m.get(p).cloned());
    let load = || -> windows::core::Result<PdfDocument> {
        // Bellekten okunur: açık PDF başka programlarca silinebilir ve yeniden yazılabilir.
        let s = InMemoryRandomAccessStream::new()?;
        let w = DataWriter::CreateDataWriter(&s)?;
        w.WriteBytes(&bytes)?;
        w.StoreAsync()?.get()?;
        w.DetachStream()?;
        s.Seek(0)?;
        match &pass {
            Some(k) => PdfDocument::LoadFromStreamWithPasswordAsync(&s, &HSTRING::from(k.as_str()))?.get(),
            None => PdfDocument::LoadFromStreamAsync(&s)?.get(),
        }
    };
    let doc = load().map_err(|e| match e.code().0 as u32 {
        0x8007_052B => if pass.is_some() { WRONG } else { NEED }.to_string(),
        _ => tr("Bu PDF açılamadı, bozuk olabilir.", "This PDF couldn't be opened; it may be damaged.").into(),
    })?;
    g.retain(|o| o.path != p);
    if g.len() >= 3 {
        g.remove(0);
    }
    g.push(Open { path: p.into(), time, size, doc: doc.clone() });
    Ok(doc)
}
pub fn decode(rq: &Req) -> Res<Out> {
    let f = wic();
    let d = doc(&rq.path)?;
    let bad = |e: windows::core::Error| trf!("Sayfa çizilemedi: {}", "The page couldn't be drawn: {}", e.message());
    let n = d.PageCount().map_err(bad)?;
    if n == 0 {
        return Err(tr("Bu PDF'te sayfa yok.", "This PDF has no pages.").into());
    }
    let i = if rq.page == u32::MAX { 0 } else { rq.page.min(n - 1) };
    let p = d.GetPage(i).map_err(bad)?;
    let s = p.Size().map_err(bad)?;
    let (sw, sh) = (s.Width.max(1.0), s.Height.max(1.0));
    let long = sw.max(sh);
    let k = if rq.svg_px > 0 {
        rq.svg_px as f32 / long
    } else if let Some((mw, mh)) = rq.max {
        (mw as f32 / sw).min(mh as f32 / sh)
    } else {
        300.0 / 96.0 // dışa aktarma: baskı kalitesi
    };
    let k = k.min(8192.0 / long);
    let (w, h) = (((sw * k).round() as u32).max(1), ((sh * k).round() as u32).max(1));
    let draw = || -> windows::core::Result<_> {
        unsafe {
            let o = PdfPageRenderOptions::new()?;
            o.SetDestinationWidth(w)?;
            o.SetDestinationHeight(h)?;
            o.SetIsIgnoringHighContrast(true)?;
            o.SetBitmapEncoderId(CLSID_WICBmpEncoder)?; // sıkıştırmasız: PNG'den çok daha hızlı
            let out = InMemoryRandomAccessStream::new()?;
            p.RenderWithOptionsToStreamAsync(&out, &o)?.get()?;
            let _ = p.Close();
            let st: IStream = CreateStreamOverRandomAccessStream(&out.cast::<windows::core::IUnknown>()?)?;
            st.Seek(0, STREAM_SEEK_SET, None)?;
            f.CreateDecoderFromStream(&st, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)
        }
    };
    let (mut pix, _) = wic_frame(&draw().map_err(bad)?, None, 1, &mut vec![])?;
    pix.data.chunks_exact_mut(4).for_each(|c| c[3] = 255);
    pix.opaque = true;
    let mm = |v: f32| (v / 96.0 * 25.4).round();
    let mut facts = vec![(tr("Sayfa", "Page").into(), format!("{} / {n}", i + 1)), (tr("Sayfa ölçüsü", "Page size").into(), format!("{} × {} mm", mm(sw), mm(sh)))];
    if d.IsPasswordProtected().unwrap_or(false) {
        facts.push((tr("Koruma", "Protection").into(), tr("Parolalı", "Password").into()));
    }
    let info = Info { nat: ((sw.round() as u32).max(1), (sh.round() as u32).max(1)), page: i, pages: n, facts, ..Default::default() };
    Ok(Out { pix: Arc::new(pix), hdr: None, info })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Biri dikey, biri yatay iki sayfalı en küçük geçerli PDF.
    fn sample() -> Vec<u8> {
        let objs = [
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]>>",
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 600]/Contents 5 0 R>>",
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 300]>>",
            "<</Length 27>>stream\n1 0 0 rg 0 300 300 300 re f\nendstream",
        ];
        let (mut s, mut at) = (String::from("%PDF-1.4\n"), vec![]);
        for (i, o) in objs.iter().enumerate() {
            at.push(s.len());
            s += &format!("{} 0 obj{o}endobj\n", i + 1);
        }
        let x = s.len();
        s += "xref\n0 6\n0000000000 65535 f \n";
        at.iter().for_each(|a| s += &format!("{a:010} 00000 n \n"));
        s += &format!("trailer<</Size 6/Root 1 0 R>>\nstartxref\n{x}\n%%EOF");
        s.into_bytes()
    }
    #[test]
    fn pages_render() {
        let d = std::env::temp_dir().join(format!("better-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (p, bad) = (d.join("a.pdf"), d.join("b.pdf"));
        std::fs::write(&p, sample()).unwrap();
        std::fs::write(&bad, "PDF degil").unwrap();
        let get = |page| decode(&Req { page, max: Some((200, 200)), ..Req::full(&p) }).unwrap();
        let (a, b) = (get(0), get(1));
        assert_eq!((a.info.pages, a.pix.w, a.pix.h), (2, 100, 200));
        assert_eq!((b.info.page, b.pix.w, b.pix.h), (1, 200, 100));
        let px = |x: usize, y: usize| &a.pix.data[(y * 100 + x) * 4..][..4];
        assert_eq!(px(50, 50), [0, 0, 255, 255]); // üst yarı kırmızı (BGRA)
        assert_eq!(px(50, 150), [255, 255, 255, 255]);
        assert_eq!(get(99).info.page, 1); // sınır dışı sayfa sonuncuya iner
        std::fs::remove_file(&p).unwrap(); // açık belge dosyayı kilitlemez
        assert!(decode(&Req::full(&bad)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
