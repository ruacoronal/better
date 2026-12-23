//! Direct3D 11 + Direct2D + DirectComposition çizim katmanı.
//! Video (mpv) ve arayüz ayrı takas zincirlerinde durur, GPU'da üst üste birleştirilir.
use crate::dil::tr;
use crate::decode::Pix;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use windows::core::{Interface, Result, PCWSTR};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> R {
        r(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C(pub f32, pub f32, pub f32, pub f32);
impl C {
    pub const fn hex(v: u32) -> C {
        C((v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn a(self, a: f32) -> C {
        C(self.0, self.1, self.2, a)
    }
    pub fn fade(self, k: f32) -> C {
        C(self.0, self.1, self.2, self.3 * k)
    }
    pub fn mix(self, o: C, t: f32) -> C {
        C(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t, self.3 + (o.3 - self.3) * t)
    }
    pub fn f(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
}
pub const WHITE: C = C(1.0, 1.0, 1.0, 1.0);
pub const BLACK: C = C(0.0, 0.0, 0.0, 1.0);

pub struct Theme {
    pub dark: bool,
    pub canvas: C,
    pub glass: C,
    pub glass_solid: C,
    pub text: C,
    pub dim: C,
    pub fill: C,
    pub fill2: C,
    pub line: C,
    pub accent: C,
    /// Vurgu rengi üstündeki yazı.
    pub on: C,
    pub danger: C,
    /// Windows karşıtlık teması açık.
    pub hc: bool,
}
impl Theme {
    /// Windows karşıtlık temasının renkleri: zemin, yazı, vurgu, vurgu üstü yazı. Saydamlık kullanılmaz.
    pub fn contrast(c: [u32; 4]) -> Theme {
        let [bg, fg, ac, on] = c.map(C::hex);
        let dark = bg.0 * 0.3 + bg.1 * 0.59 + bg.2 * 0.11 < 0.5;
        Theme { dark, canvas: bg, glass: bg, glass_solid: bg, text: fg, dim: fg, fill: bg.mix(fg, 0.14), fill2: bg.mix(fg, 0.45), line: fg, accent: ac, on, danger: C::hex(if dark { 0xff8a80 } else { 0xb00020 }), hc: true }
    }
    pub fn new(dark: bool) -> Theme {
        if dark {
            Theme {
                dark,
                canvas: C::hex(0x18181a),
                glass: C(0.13, 0.13, 0.15, 0.58),
                glass_solid: C(0.105, 0.105, 0.115, 0.88),
                text: WHITE.a(0.93),
                dim: WHITE.a(0.58),
                fill: WHITE.a(0.09),
                fill2: WHITE.a(0.17),
                line: WHITE.a(0.10),
                accent: C::hex(0x0a84ff),
                on: WHITE,
                hc: false,
                danger: C::hex(0xff453a),
            }
        } else {
            Theme {
                dark,
                canvas: C::hex(0xe9e9ec),
                glass: C(0.985, 0.985, 0.99, 0.64),
                glass_solid: C(0.97, 0.97, 0.975, 0.95),
                text: BLACK.a(0.87),
                dim: BLACK.a(0.56),
                fill: BLACK.a(0.06),
                fill2: BLACK.a(0.12),
                line: BLACK.a(0.10),
                accent: C::hex(0x007aff),
                on: WHITE,
                hc: false,
                danger: C::hex(0xff3b30),
            }
        }
    }
}

struct Shared<T>(T);
// ID3D11Device iş parçacığı güvenlidir (tek iş parçacığı bayrağı verilmedi).
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}
static D3D: OnceLock<Shared<ID3D11Device>> = OnceLock::new();
pub fn d3d() -> &'static ID3D11Device {
    &D3D.get_or_init(|| unsafe {
        let mut dev = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        for ty in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            if D3D11CreateDevice(None, ty, None, flags, Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0]), D3D11_SDK_VERSION, Some(&mut dev), None, None).is_ok() {
                break;
            }
        }
        Shared(dev.expect("Direct3D başlatılamadı"))
    })
    .0
}

/// Arka plan iş parçacığında oluşturulan doku; arayüz iş parçacığı hiç beklemez.
pub struct Tex {
    tiles: Vec<(ID3D11Texture2D, R)>,
    pub w: u32,
    pub h: u32,
    pub opaque: bool,
}
unsafe impl Send for Tex {}
const TILE: u32 = 8192;
pub fn upload(p: &Pix) -> std::result::Result<Tex, String> {
    let mut tiles = vec![];
    let step = if p.w <= 16384 && p.h <= 16384 { 16384 } else { TILE };
    for y in (0..p.h).step_by(step as usize) {
        for x in (0..p.w).step_by(step as usize) {
            let (w, h) = ((p.w - x).min(step), (p.h - y).min(step));
            let d = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let s = D3D11_SUBRESOURCE_DATA { pSysMem: p.data[(y as usize * p.w as usize + x as usize) * 4..].as_ptr() as *const _, SysMemPitch: p.w * 4, SysMemSlicePitch: 0 };
            let mut t = None;
            unsafe { d3d().CreateTexture2D(&d, Some(&s), Some(&mut t)) }.map_err(|_| tr("Ekran kartı belleği yetersiz", "Not enough graphics memory").to_string())?;
            tiles.push((t.unwrap(), r(x as f32, y as f32, w as f32, h as f32)));
        }
    }
    Ok(Tex { tiles, w: p.w, h: p.h, opaque: p.opaque })
}
pub struct Img {
    pub tiles: Vec<(ID2D1Bitmap1, R)>,
    pub w: u32,
    pub h: u32,
    pub opaque: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al {
    L,
    C,
    R,
}
/// Yazı biçimi: boyut (×10), ağırlık, hiza, simge mi, çok satırlı mı.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ts(pub u16, pub u16, pub Al, pub bool, pub bool);
impl Ts {
    pub const fn new(size: f32, weight: u16) -> Ts {
        Ts((size * 10.0) as u16, weight, Al::L, false, false)
    }
    pub const fn icon(size: f32) -> Ts {
        Ts((size * 10.0) as u16, 400, Al::C, true, false)
    }
    /// Dolu ikon.
    pub const fn fill(size: f32) -> Ts {
        Ts((size * 10.0) as u16, 700, Al::C, true, false)
    }
    pub const fn c(self) -> Ts {
        Ts(self.0, self.1, Al::C, self.3, self.4)
    }
    pub const fn r(self) -> Ts {
        Ts(self.0, self.1, Al::R, self.3, self.4)
    }
    pub const fn wrap(self) -> Ts {
        Ts(self.0, self.1, self.2, self.3, true)
    }
}

pub struct Gfx {
    pub ctx: ID2D1DeviceContext,
    pub factory: ID2D1Factory1,
    swap: IDXGISwapChain1,
    comp: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    video: IDCompositionVisual2,
    frost: Vec<Frost>,
    /// Bu karede videonun üstüne çizilen cam yüzeyler.
    plates: RefCell<Vec<(R, f32, f32)>>,
    has_video: bool,
    fx_sat: ID2D1Effect,
    font_sets: Fonts,
    back: Option<ID2D1Bitmap1>,
    scene: Option<ID2D1Bitmap1>,
    small: Option<ID2D1Bitmap1>,
    blur: Option<ID2D1Bitmap1>,
    fx_blur: ID2D1Effect,
    fx_color: ID2D1Effect,
    /// sRGB'den ekranın renk profiline; profil sıradansa yok.
    fx_mon: Option<ID2D1Effect>,
    brush: ID2D1SolidColorBrush,
    glass: Option<ID2D1BitmapBrush1>,
    checker: Option<ID2D1BitmapBrush1>,
    dw: IDWriteFactory,
    fonts: HashMap<Ts, IDWriteTextFormat>,
    pub scale: f32,
    /// Ekran okuyucu açıkken bu karede yazılan metinler.
    pub rec: Option<Vec<(R, String)>>,
    /// Karşıtlık teması renkleri (yoksa kapalı).
    pub contrast: Option<[u32; 4]>,
    pub px: (u32, u32),
    pub backdrop: bool,
    /// Sahne keskin değil, bulanık çizilsin (medya merkezi arka planı).
    pub soft: bool,
    pub theme: Theme,
}
/// Programın içine gömülü yazı tipleri; Windows'a hiçbir şey kurulmaz.
struct Fonts {
    all: Option<IDWriteFontCollection>,
    _loader: Option<IDWriteInMemoryFontFileLoader>,
}
fn embedded(dw: &IDWriteFactory) -> Result<Fonts> {
    unsafe {
        let f: IDWriteFactory5 = dw.cast()?;
        let l = f.CreateInMemoryFontFileLoader()?;
        f.RegisterFontFileLoader(&l)?;
        let b = f.CreateFontSetBuilder()?;
        for d in [&include_bytes!("../varlik/Inter.ttf")[..], &include_bytes!("../varlik/Phosphor.ttf")[..], &include_bytes!("../varlik/Phosphor-Fill.ttf")[..]] {
            b.AddFontFile(&l.CreateInMemoryFontFileReference(&f, d.as_ptr() as *const _, d.len() as u32, None)?)?;
        }
        Ok(Fonts { all: Some(f.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?.cast()?), _loader: Some(l) })
    }
}
/// Pencere dışında, dosyaya çizim için gömülü yazı tipleri.
pub fn fonts(dw: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    let f = embedded(dw).ok()?;
    let v = f.all.clone();
    std::mem::forget(f); // yükleyici program boyunca yaşar
    v
}
/// Videonun aynı takas zincirini gösteren, panel biçiminde kırpılmış bulanık katman.
struct Frost {
    outer: IDCompositionVisual2,
    inner: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    group: IDCompositionEffectGroup,
    now: Option<(R, f32, f32)>,
}
const FROSTS: usize = 8;
const BLUR_DIV: f32 = 4.0;

impl Gfx {
    pub fn new(hwnd: HWND, w: u32, h: u32, scale: f32, dark: bool) -> Result<Gfx> {
        unsafe {
            let dxdev: IDXGIDevice1 = d3d().cast()?;
            let _ = dxdev.SetMaximumFrameLatency(1);
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let ddev = factory.CreateDevice(&dxdev)?;
            let ctx = ddev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let fac: IDXGIFactory2 = dxdev.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = fac.CreateSwapChainForComposition(&dxdev, &desc, None)?;
            // Bulanıklık efektleri yalnızca üçüncü sürüm aygıtta var (Windows 10+).
            let comp: IDCompositionDesktopDevice = DCompositionCreateDevice3(&dxdev).or_else(|_| DCompositionCreateDevice2(&dxdev))?;
            let target = comp.CreateTargetForHwnd(hwnd, true)?;
            let root = comp.CreateVisual()?;
            let video = comp.CreateVisual()?;
            let ui = comp.CreateVisual()?;
            ui.SetContent(&swap)?;
            root.AddVisual(&video, false, None)?;
            // Bulanık katmanlar desteklenmezse paneller düz koyu yüzeye döner.
            let frost = frosts(&comp, &root, &video).unwrap_or_else(|e| { if std::env::var_os("BETTER_OLCUM").is_some() { eprintln!("cam katmani: {e:?}"); } vec![] });
            root.AddVisual(&ui, true, frost.last().map_or(&video, |f| &f.outer))?;
            target.SetRoot(&root)?;
            comp.Commit()?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font_sets = embedded(&dw).unwrap_or(Fonts { all: None, _loader: None });
            let fx_blur = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            fx_blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &12f32.to_ne_bytes())?;
            fx_blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_ne_bytes())?;
            // Bulanık zeminde renkleri canlandırır; camın gri görünmesini önler.
            let fx_sat = ctx.CreateEffect(&CLSID_D2D1Saturation)?;
            fx_sat.SetValue(D2D1_SATURATION_PROP_SATURATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &1.5f32.to_ne_bytes())?;
            let fx_color = ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            let brush = ctx.CreateSolidColorBrush(&WHITE.f(), None)?;
            let mut g = Gfx {
                ctx, factory, swap, comp, _target: target, video, frost, plates: RefCell::new(vec![]), has_video: false, fx_sat, font_sets, back: None, scene: None, small: None, blur: None, fx_blur, fx_mon: None, fx_color, brush, glass: None, checker: None, dw,
                fonts: HashMap::new(), scale, rec: None, contrast: crate::shell::contrast(), px: (w, h), backdrop: false, soft: false, theme: Theme::new(dark),
            };
            g.make_targets()?;
            Ok(g)
        }
    }
    fn bitmap(&self, w: u32, h: u32, dpi: f32) -> Result<ID2D1Bitmap1> {
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: w.max(1), height: h.max(1) }, None, 0, &p) }
    }
    fn make_targets(&mut self) -> Result<()> {
        unsafe {
            let dpi = 96.0 * self.scale;
            self.ctx.SetDpi(dpi, dpi);
            let s: IDXGISurface = self.swap.GetBuffer(0)?;
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            self.back = Some(self.ctx.CreateBitmapFromDxgiSurface(&s, Some(&p))?);
            let (w, h) = self.px;
            self.scene = Some(self.bitmap(w, h, dpi)?);
            let (bw, bh) = ((w as f32 / BLUR_DIV).ceil() as u32, (h as f32 / BLUR_DIV).ceil() as u32);
            self.small = Some(self.bitmap(bw, bh, dpi)?);
            self.blur = Some(self.bitmap(bw, bh, dpi)?);
            let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
            let br = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: BLUR_DIV, M12: 0.0, M21: 0.0, M22: BLUR_DIV, M31: 0.0, M32: 0.0 } };
            self.glass = Some(self.ctx.CreateBitmapBrush(self.blur.as_ref().unwrap(), Some(&bp), Some(&br))?);
            Ok(())
        }
    }
    pub fn resize(&mut self, w: u32, h: u32, scale: f32) -> Result<()> {
        if (w, h) == self.px && scale == self.scale {
            return Ok(());
        }
        unsafe {
            self.ctx.SetTarget(None);
            self.glass = None;
            self.checker = None;
            (self.back, self.scene, self.small, self.blur) = (None, None, None, None);
            self.px = (w.max(1), h.max(1));
            self.scale = scale;
            self.swap.ResizeBuffers(0, self.px.0, self.px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            self.make_targets()
        }
    }
    /// Pencere boyutu, mantıksal birim (DIP).
    pub fn size(&self) -> (f32, f32) {
        (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale)
    }
    /// mpv'nin takas zincirini video katmanına bağlar (0: kaldır).
    pub fn set_video(&mut self, swap: i64) {
        unsafe {
            let p = swap as *mut std::ffi::c_void;
            let u = if swap == 0 { None } else { windows::core::IUnknown::from_raw_borrowed(&p) };
            self.has_video = u.is_some();
            let _ = self.video.SetContent(u);
            for f in &self.frost {
                let _ = f.inner.SetContent(u);
            }
            let _ = self.comp.Commit();
        }
    }
    /// Bulanık katmanları bu karede çizilen panellerle eşler.
    fn sync_frost(&mut self) {
        let v = self.plates.take();
        let s = self.scale;
        let mut dirty = false;
        for (i, f) in self.frost.iter_mut().enumerate() {
            let want = v.get(i).copied();
            if want == f.now {
                continue;
            }
            dirty = true;
            f.now = want;
            let (a, rad, k) = want.unwrap_or((r(0.0, 0.0, 0.0, 0.0), 0.0, 0.0));
            unsafe {
                let c = &f.clip;
                let _ = c.SetLeft2(a.x * s);
                let _ = c.SetTop2(a.y * s);
                let _ = c.SetRight2(a.right() * s);
                let _ = c.SetBottom2(a.bottom() * s);
                let q = rad * s;
                let _ = c.SetTopLeftRadiusX2(q);
                let _ = c.SetTopLeftRadiusY2(q);
                let _ = c.SetTopRightRadiusX2(q);
                let _ = c.SetTopRightRadiusY2(q);
                let _ = c.SetBottomLeftRadiusX2(q);
                let _ = c.SetBottomLeftRadiusY2(q);
                let _ = c.SetBottomRightRadiusX2(q);
                let _ = c.SetBottomRightRadiusY2(q);
                let _ = f.group.SetOpacity2(k);
            }
        }
        if dirty {
            unsafe {
                let _ = self.comp.Commit();
            }
        }
    }

    // ---- kare akışı: sahne → bulanık kopya → arayüz
    pub fn begin_scene(&mut self, bg: Option<C>) {
        unsafe {
            self.ctx.SetTarget(self.scene.as_ref().unwrap());
            self.ctx.BeginDraw();
            self.ctx.SetTransform(&Matrix3x2::identity());
            self.ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.ctx.Clear(Some(&bg.unwrap_or(C(0.0, 0.0, 0.0, 0.0)).f()));
            self.backdrop = bg.is_some();
        }
    }
    pub fn begin_ui(&mut self) {
        unsafe {
            let c = &self.ctx;
            c.SetTransform(&Matrix3x2::identity());
            if self.backdrop {
                c.SetTarget(self.small.as_ref().unwrap());
                let (w, h) = (self.px.0 as f32 / self.scale / BLUR_DIV, self.px.1 as f32 / self.scale / BLUR_DIV);
                c.DrawBitmap(self.scene.as_ref().unwrap(), Some(&r(0.0, 0.0, w, h).d2d()), 1.0, D2D1_INTERPOLATION_MODE_MULTI_SAMPLE_LINEAR, None, None);
                self.fx_sat.SetInput(0, self.small.as_ref().unwrap(), true);
                if let Ok(o) = self.fx_sat.GetOutput() {
                    self.fx_blur.SetInput(0, &o, true);
                }
                c.SetTarget(self.blur.as_ref().unwrap());
                if let Ok(o) = self.fx_blur.GetOutput() {
                    c.DrawImage(&o, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                }
            }
            c.SetTarget(self.back.as_ref().unwrap());
            c.Clear(Some(&C(0.0, 0.0, 0.0, 0.0).f()));
            let (w, h) = self.size();
            if self.soft {
                let b = self.blur.as_ref().unwrap();
                let s = b.GetSize();
                c.DrawBitmap(b, Some(&r(0.0, 0.0, s.width * BLUR_DIV, s.height * BLUR_DIV).d2d()), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            } else {
                c.DrawBitmap(self.scene.as_ref().unwrap(), Some(&r(0.0, 0.0, w, h).d2d()), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            }
        }
    }
    /// Kareyi gösterir. `Err` aygıtın kaybolduğunu bildirir (sürücü güncellemesi, uyku vb.).
    pub fn end(&mut self, vsync: bool) -> Result<()> {
        unsafe {
            self.ctx.EndDraw(None, None)?;
            self.ctx.SetTarget(None);
            let r = self.swap.Present(vsync as u32, DXGI_PRESENT(0)).ok();
            self.sync_frost();
            r
        }
    }

    pub fn kit(&self) -> crate::isaret::Kit {
        crate::isaret::Kit { factory: self.factory.clone(), dw: self.dw.clone(), fonts: self.font_sets.all.clone() }
    }
    // ---- ilkel çizimler
    pub fn col(&self, c: C) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.f()) };
        &self.brush
    }
    pub fn rect(&self, a: R, c: C) {
        unsafe { self.ctx.FillRectangle(&a.d2d(), self.col(c)) }
    }
    pub fn round(&self, a: R, rad: f32, c: C) {
        let rr = D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad };
        unsafe { self.ctx.FillRoundedRectangle(&rr, self.col(c)) }
    }
    pub fn ring(&self, a: R, rad: f32, c: C, w: f32) {
        let i = a.inset(w / 2.0);
        let rr = D2D1_ROUNDED_RECT { rect: i.d2d(), radiusX: (rad - w / 2.0).max(0.0), radiusY: (rad - w / 2.0).max(0.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rr, self.col(c), w, None) }
    }
    pub fn circle(&self, x: f32, y: f32, rad: f32, c: C) {
        self.round(r(x - rad, y - rad, rad * 2.0, rad * 2.0), rad, c)
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: C, w: f32) {
        unsafe { self.ctx.DrawLine(D2D_POINT_2F { x: x0, y: y0 }, D2D_POINT_2F { x: x1, y: y1 }, self.col(c), w, None) }
    }
    pub fn shadow(&self, a: R, rad: f32, spread: f32, k: f32) {
        // Dışa doğru hızla sönen katmanlar: kenarı belli olmayan yumuşak gölge.
        let n = 14;
        for i in 0..n {
            let t = 1.0 - i as f32 / n as f32;
            let d = spread * t * t;
            self.round(r(a.x - d, a.y - d + spread * 0.22, a.w + 2.0 * d, a.h + 2.0 * d), rad + d, BLACK.a(k / n as f32 * (0.35 + 1.3 * (1.0 - t))));
        }
    }
    /// Arkasındaki sahneyi bulanıklaştıran cam yüzey.
    pub fn panel(&self, a: R, rad: f32, k: f32, shadow: bool) {
        if k <= 0.003 {
            return;
        }
        if shadow {
            self.shadow(a, rad, 22.0, if self.theme.dark { 0.36 } else { 0.15 } * k);
        }
        let rr = D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad };
        if self.backdrop {
            unsafe {
                let g = self.glass.as_ref().unwrap();
                g.SetOpacity(k);
                self.ctx.FillRoundedRectangle(&rr, g);
            }
            self.round(a, rad, self.theme.glass.fade(k));
        } else if self.has_video && self.plates.borrow().len() < self.frost.len() {
            self.plates.borrow_mut().push((a, rad, k));
            self.round(a, rad, self.theme.glass.fade(k));
        } else {
            self.round(a, rad, self.theme.glass_solid.fade(k));
        }
        if rad > 0.0 {
            self.edge(a, rad, k);
        }
    }
    /// Camın ışık vuran üst kenarı parlak, altı sönük ince çizgisi.
    pub fn edge(&self, a: R, rad: f32, k: f32) {
        if self.theme.hc {
            return self.ring(a, rad, self.theme.line.fade(k), 1.5);
        }
        let (hi, lo) = if self.theme.dark { (WHITE.a(0.34 * k), WHITE.a(0.07 * k)) } else { (WHITE.a(0.95 * k), BLACK.a(0.09 * k)) };
        let w = 1.0f32.max(1.25 / self.scale);
        let i = a.inset(w / 2.0);
        let q = (rad - w / 2.0).max(0.0);
        if let Some(b) = self.grad(a, hi, lo) {
            let rr = D2D1_ROUNDED_RECT { rect: i.d2d(), radiusX: q, radiusY: q };
            unsafe { self.ctx.DrawRoundedRectangle(&rr, &b, w, None) }
        }
        if !self.theme.dark {
            // Açık zeminde camın sınırı belli olsun.
            self.ring(a.inset(-0.5), rad + 0.5, BLACK.a(0.07 * k), 0.7);
        }
    }
    /// Yuvarlatılmış dikey geçiş.
    pub fn fade_r(&self, a: R, rad: f32, top: C, bottom: C) {
        if let Some(b) = self.grad(a, top, bottom) {
            let rr = D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad };
            unsafe { self.ctx.FillRoundedRectangle(&rr, &b) }
        }
    }
    fn grad(&self, a: R, top: C, bottom: C) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let st = [D2D1_GRADIENT_STOP { position: 0.0, color: top.f() }, D2D1_GRADIENT_STOP { position: 1.0, color: bottom.f() }];
            let sc = self.ctx.CreateGradientStopCollection(&st, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED).ok()?;
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: 0.0, y: a.y }, endPoint: D2D_POINT_2F { x: 0.0, y: a.bottom() } };
            self.ctx.CreateLinearGradientBrush(&p, None, &sc).ok()
        }
    }
    pub fn fade_v(&self, a: R, top: C, bottom: C) {
        if let Some(b) = self.grad(a, top, bottom) {
            unsafe { self.ctx.FillRectangle(&a.d2d(), &b) }
        }
    }
    pub fn clip(&self, a: R) {
        unsafe { self.ctx.PushAxisAlignedClip(&a.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }
    pub fn unclip(&self) {
        unsafe { self.ctx.PopAxisAlignedClip() }
    }

    // ---- metin
    fn font(&mut self, t: Ts) -> IDWriteTextFormat {
        if let Some(f) = self.fonts.get(&t) {
            return f.clone();
        }
        unsafe {
            let fam = match (&self.font_sets.all, t.3, t.1) {
                (None, true, _) => windows::core::w!("Segoe Fluent Icons"),
                (None, ..) => windows::core::w!("Segoe UI"),
                (_, true, 700) => windows::core::w!("Phosphor-Fill"),
                (_, true, _) => windows::core::w!("Phosphor"),
                _ => windows::core::w!("Inter"),
            };
            let weight = if t.3 { 400 } else { t.1 as i32 };
            let f = self
                .dw
                .CreateTextFormat(fam, self.font_sets.all.as_ref(), DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.0 as f32 / 10.0, windows::core::w!("tr-TR"))
                .expect("yazı tipi");
            if let Ok(f3) = f.cast::<IDWriteTextFormat3>() {
                // Küçük yazıda geniş, başlıkta sıkı harf biçimleri (SF Text / SF Display ayrımı gibi)
                let _ = f3.SetAutomaticFontAxes(DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE);
            }
            let _ = f.SetTextAlignment(match t.2 {
                Al::L => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::C => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(if t.4 { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER });
            let _ = f.SetWordWrapping(if t.4 { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            if !t.3 && !t.4 {
                if let Ok(s) = self.dw.CreateEllipsisTrimmingSign(&f) {
                    let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &s);
                }
            }
            self.fonts.insert(t, f.clone());
            f
        }
    }
    pub fn text(&mut self, s: &str, a: R, t: Ts, c: C) {
        if s.is_empty() || a.w <= 0.0 || c.3 <= 0.003 {
            return;
        }
        if let Some(v) = &mut self.rec {
            // Simge yazı tipindeki karakterler okunmaz.
            if !s.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)) {
                v.push((a, s.into()));
            }
        }
        let f = self.font(t);
        let u: Vec<u16> = s.encode_utf16().collect();
        let opt = if t.3 { D2D1_DRAW_TEXT_OPTIONS_NONE } else { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP };
        unsafe { self.ctx.DrawText(&u, &f, &a.d2d(), self.col(c), opt, DWRITE_MEASURING_MODE_NATURAL) }
    }
    pub fn measure(&mut self, s: &str, t: Ts, maxw: f32) -> (f32, f32) {
        let f = self.font(Ts(t.0, t.1, Al::L, t.3, t.4));
        let u: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(l) = self.dw.CreateTextLayout(&u, &f, maxw, 4000.0) else { return (0.0, 0.0) };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            (m.widthIncludingTrailingWhitespace.ceil(), m.height.ceil())
        }
    }

    // ---- görüntü
    pub fn img(&self, t: &Tex) -> Option<Img> {
        let p = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let mut tiles = vec![];
        for (x, a) in &t.tiles {
            let s: IDXGISurface = x.cast().ok()?;
            tiles.push((unsafe { self.ctx.CreateBitmapFromDxgiSurface(&s, Some(&p)).ok()? }, *a));
        }
        Some(Img { tiles, w: t.w, h: t.h, opaque: t.opaque })
    }
    /// Görüntüyü `m` dönüşümüyle (görüntü pikseli → DIP) çizer. `color` 5×4 renk matrisidir.
    /// Çizim karesi: önceden çarpılmış BGRA.
    pub fn tile(&self, px: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap1> {
        let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr().cast()), w * 4, &p).ok() }
    }
    /// Çizim karelerini tek dönüşümle yan yana koyar.
    pub fn draw_tiles<'a>(&self, v: impl Iterator<Item = (&'a ID2D1Bitmap1, R)>, m: Matrix3x2) {
        unsafe {
            self.ctx.SetTransform(&m);
            self.ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            let k = (m.M11 * m.M11 + m.M12 * m.M12).sqrt() * self.scale;
            let ip = if k < 0.999 { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC } else { D2D1_INTERPOLATION_MODE_LINEAR };
            for (b, a) in v {
                let q = a.d2d();
                self.ctx.DrawBitmap(b, Some(&q), 1.0, ip, None, None);
            }
            self.ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.ctx.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 });
        }
    }
    pub fn draw_img(&self, i: &Img, m: Matrix3x2, opacity: f32, sharp: bool, color: Option<&[f32; 20]>) {
        unsafe {
            self.ctx.SetTransform(&m);
            let k = (m.M11 * m.M11 + m.M12 * m.M12).sqrt() * self.scale;
            let ip = if sharp {
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR
            } else if (k - 1.0).abs() < 0.001 {
                D2D1_INTERPOLATION_MODE_LINEAR
            } else {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            };
            // Karolar arasında kenar yumuşatma çizgisi oluşmasın.
            if i.tiles.len() > 1 {
                self.ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            }
            for (b, a) in &i.tiles {
                if let Some(cm) = color {
                    let bytes: Vec<u8> = cm.iter().flat_map(|f| f.to_ne_bytes()).collect();
                    let _ = self.fx_color.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &bytes);
                    let _ = self.fx_color.SetValue(D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT.0 as u32, D2D1_PROPERTY_TYPE_BOOL, &1u32.to_ne_bytes());
                    self.fx_color.SetInput(0, b, true);
                }
                let mut o = color.and_then(|_| self.fx_color.GetOutput().ok());
                if let Some(fx) = &self.fx_mon {
                    match &o {
                        Some(o) => fx.SetInput(0, o, true),
                        None => fx.SetInput(0, b, true),
                    }
                    o = fx.GetOutput().ok();
                }
                if color.is_some() || self.fx_mon.is_some() {
                    if let Some(o) = o {
                        // Efekt çıktısı bitmap DPI'ını tanımaz, pikselleri ekran DPI'ıyla ölçer; farkı dönüşüm kapatır.
                        let s = self.scale;
                        self.ctx.SetTransform(&Matrix3x2 { M11: m.M11 * s, M12: m.M12 * s, M21: m.M21 * s, M22: m.M22 * s, M31: m.M31, M32: m.M32 });
                        self.ctx.DrawImage(&o, Some(&D2D_POINT_2F { x: a.x / s, y: a.y / s }), None, ip, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                    }
                } else {
                    self.ctx.DrawBitmap(b, Some(&a.d2d()), opacity, ip, None, None);
                }
            }
            self.ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.ctx.SetTransform(&Matrix3x2::identity());
        }
    }
    /// Köşeleri yuvarlatılmış, kutuyu dolduracak biçimde kırpılmış küçük resim.
    pub fn cover(&self, i: &Img, a: R, rad: f32, opacity: f32) {
        self.fill_img(i, a, rad, opacity, true)
    }
    pub fn contain(&self, i: &Img, a: R, rad: f32, opacity: f32) {
        self.fill_img(i, a, rad, opacity, false)
    }
    fn fill_img(&self, i: &Img, a: R, rad: f32, opacity: f32, cover: bool) {
        let Some((b, _)) = i.tiles.first() else { return };
        let (kx, ky) = (a.w / i.w as f32, a.h / i.h as f32);
        let k = if cover { kx.max(ky) } else { kx.min(ky) };
        let (w, h) = (i.w as f32 * k, i.h as f32 * k);
        let (x, y) = (a.cx() - w / 2.0, a.cy() - h / 2.0);
        let area = if cover { a } else { r(x, y, w, h) };
        unsafe {
            let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: if k * self.scale < 0.5 { D2D1_INTERPOLATION_MODE_ANISOTROPIC } else { D2D1_INTERPOLATION_MODE_LINEAR },
            };
            let br = D2D1_BRUSH_PROPERTIES { opacity, transform: Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y } };
            if let Ok(b) = self.ctx.CreateBitmapBrush(b, Some(&bp), Some(&br)) {
                let rr = D2D1_ROUNDED_RECT { rect: area.d2d(), radiusX: rad, radiusY: rad };
                self.ctx.FillRoundedRectangle(&rr, &b);
            }
        }
    }
    /// Saydam görüntülerin altındaki dama deseni.
    pub fn checker(&mut self, a: R) {
        unsafe {
            if self.checker.is_none() {
                let (l, d) = if self.theme.dark { (0xff3a3a3cu32, 0xff2c2c2eu32) } else { (0xffffffffu32, 0xffdededfu32) };
                let mut px = vec![0u32; 32 * 32];
                for (i, p) in px.iter_mut().enumerate() {
                    *p = if (i % 32 / 16 + i / 32 / 16) % 2 == 0 { l } else { d };
                }
                let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 192.0, dpiY: 192.0, ..Default::default() };
                if let Ok(b) = self.ctx.CreateBitmap(D2D_SIZE_U { width: 32, height: 32 }, Some(px.as_ptr() as *const _), 128, &p) {
                    let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_WRAP, extendModeY: D2D1_EXTEND_MODE_WRAP, interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
                    self.checker = self.ctx.CreateBitmapBrush(&b, Some(&bp), None).ok();
                }
            }
            if let Some(b) = &self.checker {
                self.ctx.FillRectangle(&a.d2d(), b);
            }
        }
    }
    /// Fotoğrafların gösterileceği ekranın ICC profili; `None` sRGB sayılır.
    pub fn set_profile(&mut self, icc: Option<&[u8]>) {
        self.fx_mon = icc.and_then(|p| unsafe {
            let fx = self.ctx.CreateEffect(&CLSID_D2D1ColorManagement).ok()?;
            let (a, b) = (self.ctx.CreateColorContext(D2D1_COLOR_SPACE_SRGB, None).ok()?, self.ctx.CreateColorContext(D2D1_COLOR_SPACE_CUSTOM, Some(p)).ok()?);
            for (k, c) in [(D2D1_COLORMANAGEMENT_PROP_SOURCE_COLOR_CONTEXT, a), (D2D1_COLORMANAGEMENT_PROP_DESTINATION_COLOR_CONTEXT, b)] {
                fx.SetValue(k.0 as u32, D2D1_PROPERTY_TYPE_COLOR_CONTEXT, &(c.as_raw() as usize).to_ne_bytes()).ok()?;
            }
            Some(fx)
        });
    }
    pub fn set_dark(&mut self, dark: bool) {
        self.theme = match self.contrast {
            Some(c) => Theme::contrast(c),
            None => Theme::new(dark),
        };
        self.checker = None;
    }
    pub fn poly(&self, pts: &[(f32, f32)], c: C) {
        unsafe {
            let Ok(g) = self.factory.CreatePathGeometry() else { return };
            let Ok(s) = g.Open() else { return };
            s.BeginFigure(D2D_POINT_2F { x: pts[0].0, y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for p in &pts[1..] {
                s.AddLine(D2D_POINT_2F { x: p.0, y: p.1 });
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            if s.Close().is_ok() {
                self.ctx.FillGeometry(&g, self.col(c), None);
            }
        }
    }
}
fn frosts(comp: &IDCompositionDesktopDevice, root: &IDCompositionVisual2, video: &IDCompositionVisual2) -> Result<Vec<Frost>> {
    unsafe {
        let d3: IDCompositionDevice3 = comp.cast()?;
        let mut v: Vec<Frost> = vec![];
        for _ in 0..FROSTS {
            let (outer, inner) = (comp.CreateVisual()?, comp.CreateVisual()?);
            let (clip, group, blur, sat) = (d3.CreateRectangleClip()?, d3.CreateEffectGroup()?, d3.CreateGaussianBlurEffect()?, d3.CreateSaturationEffect()?);
            blur.SetStandardDeviation2(26.0)?;
            blur.SetBorderMode(D2D1_BORDER_MODE_HARD)?;
            sat.SetSaturation2(1.5)?;
            sat.SetInput(0, &blur, 0)?;
            inner.SetEffect(&sat)?;
            group.SetOpacity2(0.0)?;
            outer.SetClip(&clip)?;
            outer.SetEffect(&group)?;
            outer.AddVisual(&inner, false, None)?;
            root.AddVisual(&outer, true, v.last().map_or(video, |f: &Frost| &f.outer))?;
            v.push(Frost { outer, inner, clip, group, now: None });
        }
        Ok(v)
    }
}
#[allow(unused)]
fn _t(_: Vector2, _: PCWSTR) {}
