//! Fotoğraf üstüne işaretler (ok, kutu, metin, numara, vurgu) ve filigran.
//! Ekrandaki çizim ile dosyaya basılan aynı işlevden geçer. Gizleme alanlarını `duzelt` uygular.
use crate::decode::{Pix, Res};
use crate::duzelt::{to_view, Look};
use crate::gfx::{r, C, R};
use std::sync::OnceLock;
use windows::core::Result;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Shape {
    Arrow,
    Box,
    Text,
    Num,
    High,
    Pixel,
    Blur,
    Solid,
}
impl Shape {
    pub const ALL: [Shape; 8] = [Shape::Arrow, Shape::Box, Shape::Text, Shape::Num, Shape::High, Shape::Pixel, Shape::Blur, Shape::Solid];
    /// Altındakini geri getirilemez biçimde örten türler.
    pub fn hides(self) -> bool {
        matches!(self, Shape::Pixel | Shape::Blur | Shape::Solid)
    }
    /// Tek noktaya konanlar.
    pub fn dot(self) -> bool {
        matches!(self, Shape::Text | Shape::Num)
    }
    pub fn label(self) -> &'static str {
        use crate::dil::tr;
        match self {
            Shape::Arrow => tr("Ok", "Arrow"),
            Shape::Box => tr("Kutu", "Box"),
            Shape::Text => tr("Metin", "Text"),
            Shape::Num => tr("Numara", "Number"),
            Shape::High => tr("Vurgu", "Highlight"),
            Shape::Pixel => tr("Piksel", "Pixelate"),
            Shape::Blur => tr("Bulanık", "Blur"),
            Shape::Solid => tr("Karartma", "Cover"),
        }
    }
}
/// Uçlar özgün görüntüye oranlıdır; metin ve numara yalnız `a` noktasını (ortasını) kullanır.
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    pub shape: Shape,
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub color: u8,
    /// 0–1: çizgi kalınlığı ya da yazı boyu.
    pub size: f32,
    pub text: String,
    pub n: u32,
}
pub const COLORS: [u32; 8] = [0xff3b30, 0xff9500, 0xffcc00, 0x34c759, 0x0a84ff, 0xaf52de, 0xffffff, 0x000000];
pub fn color_name(i: u8) -> &'static str {
    use crate::dil::tr;
    [tr("Kırmızı", "Red"), tr("Turuncu", "Orange"), tr("Sarı", "Yellow"), tr("Yeşil", "Green"), tr("Mavi", "Blue"), tr("Mor", "Purple"), tr("Beyaz", "White"), tr("Siyah", "Black")][i as usize & 7]
}
impl Mark {
    pub fn rgb(&self) -> C {
        C::hex(COLORS[self.color as usize & 7])
    }
}
/// Köşe ya da kenara yazılan filigran. `at`: 0 sol üst … 8 sağ alt.
#[derive(Clone, PartialEq, Debug)]
pub struct Water {
    pub text: String,
    pub at: u8,
    pub color: u8,
    pub size: f32,
    pub alpha: f32,
}

/// Çizim için gereken ortak nesneler; geometri, çizilecek hedefin kendi fabrikasından olmalıdır.
#[derive(Clone)]
pub struct Kit {
    pub factory: ID2D1Factory1,
    pub dw: IDWriteFactory,
    pub fonts: Option<IDWriteFontCollection>,
}
/// Ekrandaki ya da dosyadaki yerleşim: orandan hedef noktaya ve uzun kenarın binde biri.
pub struct Place<'a> {
    pub map: &'a dyn Fn((f32, f32)) -> (f32, f32),
    pub unit: f32,
}
fn pt(p: (f32, f32)) -> D2D_POINT_2F {
    D2D_POINT_2F { x: p.0, y: p.1 }
}
fn ink(c: C) -> C {
    if c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11 > 0.6 { C(0.0, 0.0, 0.0, 0.9) } else { C(1.0, 1.0, 1.0, 1.0) }
}
impl Kit {
    fn layout(&self, s: &str, px: f32, weight: i32) -> Result<(IDWriteTextLayout, f32, f32)> {
        unsafe {
            let fam = if self.fonts.is_some() { windows::core::w!("Inter") } else { windows::core::w!("Segoe UI") };
            let f = self.dw.CreateTextFormat(fam, self.fonts.as_ref(), DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px.max(1.0), windows::core::w!("tr-TR"))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let u: Vec<u16> = s.encode_utf16().collect();
            let l = self.dw.CreateTextLayout(&u, &f, 1e5, 1e5)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m)?;
            Ok((l, m.width, m.height))
        }
    }
    /// İşaretin hedefte kapladığı alan (tıklama ve seçim çerçevesi için).
    pub fn bounds(&self, m: &Mark, p: &Place) -> R {
        let (a, b) = ((p.map)(m.a), (p.map)(m.b));
        match m.shape {
            Shape::Text => {
                let px = text_px(m, p);
                let (w, h) = self.layout(&m.text, px, 600).map_or((px, px), |l| (l.1, l.2));
                r(a.0 - w / 2.0 - px * 0.35, a.1 - h / 2.0 - px * 0.12, w + px * 0.7, h + px * 0.24)
            }
            Shape::Num => {
                let q = num_r(m, p);
                r(a.0 - q, a.1 - q, q * 2.0, q * 2.0)
            }
            Shape::Arrow | Shape::Box | Shape::High => span(a, b),
            _ => {
                // Ufuk düzeltilmişse eğik alanın tümü.
                let v = [(m.a.0, m.a.1), (m.b.0, m.a.1), (m.a.0, m.b.1), (m.b.0, m.b.1)].map(|q| (p.map)(q));
                let f = |k: fn(&(f32, f32)) -> f32| (v.iter().map(k).fold(f32::MAX, f32::min), v.iter().map(k).fold(f32::MIN, f32::max));
                let ((x0, x1), (y0, y1)) = (f(|q| q.0), f(|q| q.1));
                r(x0, y0, x1 - x0, y1 - y0)
            }
        }
    }
    pub fn draw(&self, rt: &ID2D1RenderTarget, marks: &[Mark], p: &Place) -> Result<()> {
        unsafe {
            let br = rt.CreateSolidColorBrush(&C(0.0, 0.0, 0.0, 1.0).f(), None)?;
            let set = |c: C| br.SetColor(&c.f());
            for m in marks.iter().filter(|m| !m.shape.hides()) {
                let (a, b) = ((p.map)(m.a), (p.map)(m.b));
                let (c, t) = (m.rgb(), thick(m, p));
                let shade = C(0.0, 0.0, 0.0, 0.28);
                match m.shape {
                    Shape::Arrow => {
                        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                        let len = (dx * dx + dy * dy).sqrt().max(0.01);
                        let (ux, uy) = (dx / len, dy / len);
                        let hl = (t * 4.6).min(len);
                        let hw = hl * 0.52;
                        let n = (b.0 - ux * hl, b.1 - uy * hl);
                        for (col, g) in [(shade, t * 0.35), (c, 0.0)] {
                            set(col);
                            let e = (n.0 + ux * hl * 0.2, n.1 + uy * hl * 0.2);
                            rt.DrawLine(pt(a), pt(e), &br, t + g * 2.0, &self.round_cap()?);
                            let v = [(b.0 + ux * g * 1.6, b.1 + uy * g * 1.6), (n.0 - uy * (hw + g) - ux * g, n.1 + ux * (hw + g) - uy * g), (n.0 + uy * (hw + g) - ux * g, n.1 - ux * (hw + g) - uy * g)];
                            let geo = self.factory.CreatePathGeometry()?;
                            let s = geo.Open()?;
                            s.BeginFigure(pt(v[0]), D2D1_FIGURE_BEGIN_FILLED);
                            s.AddLine(pt(v[1]));
                            s.AddLine(pt(v[2]));
                            s.EndFigure(D2D1_FIGURE_END_CLOSED);
                            s.Close()?;
                            rt.FillGeometry(&geo, &br, None);
                        }
                    }
                    Shape::Box => {
                        let q = D2D1_ROUNDED_RECT { rect: span(a, b).d2d(), radiusX: t, radiusY: t };
                        set(shade);
                        rt.DrawRoundedRectangle(&q, &br, t * 1.7, None);
                        set(c);
                        rt.DrawRoundedRectangle(&q, &br, t, None);
                    }
                    Shape::High => {
                        set(c.a(0.38));
                        rt.FillRectangle(&span(a, b).d2d(), &br);
                    }
                    Shape::Text => {
                        let px = text_px(m, p);
                        let (l, w, h) = self.layout(&m.text, px, 600)?;
                        let q = self.bounds(m, p);
                        set(c);
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: px * 0.28, radiusY: px * 0.28 }, &br);
                        set(ink(c));
                        rt.DrawTextLayout(pt((a.0 - w / 2.0, a.1 - h / 2.0)), &l, &br, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    }
                    Shape::Num => {
                        let q = num_r(m, p);
                        let e = |k: f32| D2D1_ELLIPSE { point: pt(a), radiusX: q * k, radiusY: q * k };
                        set(shade);
                        rt.FillEllipse(&e(1.12), &br);
                        set(c);
                        rt.FillEllipse(&e(1.0), &br);
                        set(ink(c));
                        let (l, w, h) = self.layout(&m.n.to_string(), q * if m.n > 99 { 0.85 } else { 1.15 }, 700)?;
                        rt.DrawTextLayout(pt((a.0 - w / 2.0, a.1 - h / 2.0)), &l, &br, D2D1_DRAW_TEXT_OPTIONS_NONE);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    /// Filigran her zaman çıktının kendi kenarlarına göre durur.
    pub fn water(&self, rt: &ID2D1RenderTarget, w: &Water, a: R) -> Result<()> {
        if w.text.trim().is_empty() || a.w < 4.0 || a.h < 4.0 {
            return Ok(());
        }
        let long = a.w.max(a.h);
        let mut px = long * (0.012 + 0.09 * w.size);
        let (_, tw, _) = self.layout(&w.text, px, 600)?;
        if tw > a.w * 0.94 {
            px *= a.w * 0.94 / tw;
        }
        let (l, tw, th) = self.layout(&w.text, px, 600)?;
        let pad = long * 0.02;
        let (i, j) = ((w.at % 3) as f32 / 2.0, (w.at / 3) as f32 / 2.0);
        let pos = (a.x + pad.min((a.w - tw) / 2.0) + (a.w - tw - 2.0 * pad).max(0.0) * i, a.y + pad.min((a.h - th).max(0.0) / 2.0) + (a.h - th - 2.0 * pad).max(0.0) * j);
        unsafe {
            let c = C::hex(COLORS[w.color as usize & 7]);
            let k = 0.1 + 0.9 * w.alpha;
            let br = rt.CreateSolidColorBrush(&ink(c).a(0.45 * k).f(), None)?;
            let o = px * 0.035;
            rt.DrawTextLayout(pt((pos.0 + o, pos.1 + o)), &l, &br, D2D1_DRAW_TEXT_OPTIONS_NONE);
            br.SetColor(&c.a(k).f());
            rt.DrawTextLayout(pt(pos), &l, &br, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        Ok(())
    }
    fn round_cap(&self) -> Result<ID2D1StrokeStyle> {
        let f: &ID2D1Factory = &self.factory;
        unsafe { f.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_FLAT, dashCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None) }
    }
}
fn thick(m: &Mark, p: &Place) -> f32 {
    (p.unit * (1.2 + 10.0 * m.size)).max(1.0)
}
fn text_px(m: &Mark, p: &Place) -> f32 {
    (p.unit * (12.0 + 90.0 * m.size)).max(4.0)
}
fn num_r(m: &Mark, p: &Place) -> f32 {
    (p.unit * (9.0 + 50.0 * m.size)).max(4.0)
}
fn span(a: (f32, f32), b: (f32, f32)) -> R {
    r(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

struct Free<T>(T);
// Direct2D fabrikası çok iş parçacıklı kurulur; DirectWrite nesneleri zaten paylaşılabilir.
unsafe impl<T> Send for Free<T> {}
unsafe impl<T> Sync for Free<T> {}
/// Arka planda dosyaya basmak için.
fn kit() -> Res<&'static Kit> {
    static K: OnceLock<Option<Free<Kit>>> = OnceLock::new();
    K.get_or_init(|| unsafe {
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None).ok()?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        let fonts = crate::gfx::fonts(&dw);
        Some(Free(Kit { factory, dw, fonts }))
    }).as_ref().map(|k| &k.0).ok_or_else(|| crate::dil::tr("Çizim başlatılamadı", "Drawing couldn't be started").into())
}
const TILE: u32 = 2048;
/// Düzeltilmiş ve çevrilmiş görüntünün üstüne işaretleri ve filigranı basar. `nat`: özgün ölçü.
pub fn stamp(p: &mut Pix, l: &Look, nat: (f32, f32), turn: (u8, bool, bool)) -> Res<()> {
    let water = l.water.as_ref().filter(|w| !w.text.trim().is_empty());
    let plain = water.is_none() && l.marks.iter().all(|m| m.shape.hides());
    if plain && l.paint.is_empty() {
        return Ok(());
    }
    let (w, h) = (p.w as f32, p.h as f32);
    let map = |q| {
        let v = to_view(&l.geo, nat, turn, q);
        (v.0 * w, v.1 * h)
    };
    // Kırpılmış çıktıda da işaretin fotoğraftaki boyu değişmez.
    let long = (w.max(h)) / if turn.0 % 2 == 1 { (nat.1 * l.geo.crop[3]).max(nat.0 * l.geo.crop[2]) } else { (nat.0 * l.geo.crop[2]).max(nat.1 * l.geo.crop[3]) } * nat.0.max(nat.1);
    crate::cizim::burn(p, &l.paint, &crate::cizim::Map::of(map), long / 1000.0)?;
    if plain {
        return Ok(());
    }
    let k = kit()?;
    let place = Place { map: &map, unit: long / 1000.0 };
    let es = |e: windows::core::Error| e.message();
    for ty in (0..p.h).step_by(TILE as usize) {
        for tx in (0..p.w).step_by(TILE as usize) {
            crate::sinir::check()?;
            let (tw, th) = ((p.w - tx).min(TILE), (p.h - ty).min(TILE));
            unsafe {
                let bmp = crate::decode::wic().CreateBitmap(tw, th, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).map_err(es)?;
                let props = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                let rt = k.factory.CreateWicBitmapRenderTarget(&bmp, &props).map_err(es)?;
                rt.BeginDraw();
                rt.Clear(Some(&C(0.0, 0.0, 0.0, 0.0).f()));
                rt.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: -(tx as f32), M32: -(ty as f32) });
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                k.draw(&rt, &l.marks, &place).map_err(es)?;
                if let Some(q) = water {
                    k.water(&rt, q, r(0.0, 0.0, w, h)).map_err(es)?;
                }
                rt.EndDraw(None, None).map_err(es)?;
                let mut buf = vec![0u8; tw as usize * th as usize * 4];
                bmp.CopyPixels(std::ptr::null(), tw * 4, &mut buf).map_err(es)?;
                for y in 0..th as usize {
                    let at = ((ty as usize + y) * p.w as usize + tx as usize) * 4;
                    for (d, s) in p.data[at..at + tw as usize * 4].chunks_exact_mut(4).zip(buf[y * tw as usize * 4..].chunks_exact(4)) {
                        if s[3] > 0 {
                            let q = 255 - s[3] as u32;
                            for o in 0..4 {
                                d[o] = (s[o] as u32 + (d[o] as u32 * q + 127) / 255).min(255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duzelt::Geo;
    fn white(w: u32, h: u32) -> Pix {
        Pix { w, h, data: vec![255; (w * h * 4) as usize], opaque: true }
    }
    fn at(p: &Pix, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * p.w + x) * 4) as usize;
        [p.data[i + 2], p.data[i + 1], p.data[i]]
    }
    fn mark(shape: Shape, a: (f32, f32), b: (f32, f32)) -> Mark {
        Mark { shape, a, b, color: 0, size: 0.4, text: "Ağ".into(), n: 7 }
    }
    #[test]
    fn every_mark_is_burned_in() {
        for s in Shape::ALL.into_iter().filter(|s| !s.hides()) {
            let mut p = white(400, 300);
            let l = Look { marks: vec![mark(s, (0.5, 0.5), (0.7, 0.8))], ..Default::default() };
            stamp(&mut p, &l, (400.0, 300.0), (0, false, false)).unwrap();
            let n = p.data.chunks_exact(4).filter(|c| c[0] < 200).count();
            assert!(n > 100 && at(&p, 5, 5) == [255; 3], "{s:?} {n}");
            assert!(p.data.chunks_exact(4).all(|c| c[3] == 255));
        }
    }
    /// Karo sınırını aşan büyük görüntü, çevirme ve kırpma: işaret yerinde kalır.
    #[test]
    fn marks_follow_turns_and_tiles() {
        let nat = (2600.0, 300.0);
        for turn in [(0, false, false), (1, false, false), (2, true, false), (3, false, true)] {
            let l = Look { marks: vec![mark(Shape::High, (0.75, 0.2), (0.85, 0.8))], geo: Geo { angle: 0.0, crop: [0.1, 0.0, 0.9, 1.0] }, ..Default::default() };
            let p = crate::duzelt::render(white(2600, 300), &l).unwrap();
            let mut p = crate::export::transform(p, turn.0, turn.1, turn.2).unwrap();
            stamp(&mut p, &l, nat, turn).unwrap();
            for (q, on) in [((0.80, 0.5), true), ((0.77, 0.3), true), ((0.72, 0.5), false), ((0.8, 0.1), false)] {
                let v = to_view(&l.geo, nat, turn, q);
                let c = at(&p, (v.0 * p.w as f32) as u32, (v.1 * p.h as f32) as u32);
                assert_eq!(c[1] < 220, on, "{turn:?} {q:?} {c:?}");
            }
        }
    }
    #[test]
    fn watermark_stays_inside_its_corner() {
        for at in 0..9u8 {
            let mut p = white(300, 200);
            p.data.chunks_exact_mut(4).for_each(|c| c[..3].fill(90));
            let l = Look { water: Some(Water { text: "© Better".into(), at, color: 6, size: 0.3, alpha: 1.0 }), ..Default::default() };
            stamp(&mut p, &l, (300.0, 200.0), (0, false, false)).unwrap();
            let v: Vec<(usize, usize)> = p.data.chunks_exact(4).enumerate().filter(|c| c.1[0] > 180).map(|c| (c.0 % 300, c.0 / 300)).collect();
            assert!(v.len() > 40);
            let (mx, my) = (v.iter().map(|q| q.0).sum::<usize>() / v.len(), v.iter().map(|q| q.1).sum::<usize>() / v.len());
            assert_eq!((mx * 3 / 300, my * 3 / 200), (at as usize % 3, at as usize / 3), "{at} {mx} {my}");
            assert!(v.iter().all(|q| q.0 > 1 && q.0 < 298 && q.1 > 1 && q.1 < 198));
        }
        // Uzun yazı sığana kadar küçülür
        let mut p = white(200, 60);
        stamp(&mut p, &Look { water: Some(Water { text: "çok uzun bir filigran yazısı ".repeat(4), at: 8, color: 7, size: 1.0, alpha: 1.0 }), ..Default::default() }, (200.0, 60.0), (0, false, false)).unwrap();
        assert!((0..60).all(|y| at(&p, 0, y)[0] > 200));
    }
}
