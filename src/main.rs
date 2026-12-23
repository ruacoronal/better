//! Better: hızlı fotoğraf ve video görüntüleyici.
//! Pencere, ileti döngüsü ve açılış sırası.
#![windows_subsystem = "windows"]
mod album;
mod app;
mod benzer;
mod arsiv;
mod audio;
mod ayar;
mod cizim;
mod cizimui;
mod decode;
#[cfg(feature = "arac")]
mod dev;
mod dil;
mod dosya;
mod erisim;
mod duzelt;
mod duzen;
mod export;
mod formats;
mod gfx;
mod guncel;
mod guvenli;
mod home;
mod icons;
mod isaret;
mod studyo;
mod items;
mod kur;
mod library;
mod loader;
mod meta;
mod metafile;
mod mpv;
mod muzik;
mod net;
mod pad;
mod pdf;
mod png_hizli;
mod player;
#[cfg(test)]
mod ornekler;
mod playlist;
mod shell;
mod sinir;
mod smtc;
mod ui;
mod util;
mod xcf;
mod yazdir;

use app::*;
use loader::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::Touch::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(true) };
    static SOFT: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static EAT: Cell<bool> = const { Cell::new(false) };
    static PLACE: Cell<Option<WINDOWPLACEMENT>> = const { Cell::new(None) };
    static PINCH: Cell<f32> = const { Cell::new(0.0) };
}
/// İletişim kutuları açıkken gelen iletiler uygulama durumuna yeniden girmez.
fn app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}
fn dirty() {
    DIRTY.with(|d| d.set(true));
}

pub fn dark_frame(h: HWND, dark: bool) {
    let v = BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as *const _, 4);
    }
}
fn log(t0: Instant, s: &str) {
    if std::env::var_os("BETTER_OLCUM").is_some() {
        eprintln!("{:>7.1} ms  {s}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}
fn paint() {
    let now = Instant::now();
    let dt = LAST.with(|l| l.replace(Some(now))).map_or(0.016, |t| (now - t).as_secs_f32());
    DIRTY.with(|d| d.set(false));
    SOFT.with(|d| d.set(false));
    let r = app(|a| {
        let r = a.paint(dt, true);
        if a.inside {
            cursor(a);
        }
        (r, a.busy)
    });
    match r {
        Some((Ok(()), busy)) => {
            if busy {
                dirty();
            } else {
                // Durağanlıktan sonra ilk karede animasyon sıçramasın.
                LAST.with(|l| l.set(None));
            }
        }
        Some((Err(_), _)) => restart(),
        None => {}
    }
}
/// Yeniden açılma kaydı (`saniye:sayı`): aygıt bir dakika içinde üçten çok kaybolursa sürücü bozuktur, döngüye girilmez.
fn reopen_mark(last: Option<&str>, now: u64) -> Option<String> {
    let (t, n) = last.and_then(|s| s.split_once(':')).and_then(|(t, n)| Some((t.parse::<u64>().ok()?, n.parse::<u32>().ok()?))).unwrap_or((0, 0));
    match n {
        _ if now.abs_diff(t) > 60 => Some(format!("{now}:1")),
        0..=2 => Some(format!("{t}:{}", n + 1)),
        _ => None,
    }
}
/// Süreç birazdan bitecek: oynatma ve işler durur, yarım dosyalar silinir, biten taşımaların puanı ve geçmişi yazılır.
/// Video motoru burada kapatılmaz; ekran sürücüsü yanıt vermiyorsa o adım takılabilir.
fn wind_up() {
    app(|a| a.p.stop());
    guvenli::finish();
    app(|a| {
        a.p.tidy();
        a.last_moves();
    });
}
/// Ekran kartı aygıtı kaybolduğunda (sürücü güncellemesi) program kendini aynı dosyayla yeniden açar.
fn restart() {
    let arg = app(|a| {
        a.closing();
        a.item().map(|i| i.key())
    })
    .flatten();
    wind_up();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match (reopen_mark(std::env::var("BETTER_YENIDEN").ok().as_deref(), now), std::env::current_exe()) {
        (Some(m), Ok(e)) => drop(std::process::Command::new(e).args(arg).env("BETTER_YENIDEN", m).spawn()),
        _ if util::hidden() => {}
        _ => unsafe {
            let t = util::wide(dil::tr("Ekran kartı art arda yanıt vermedi, Better kapanıyor.\n\nEkran kartı sürücüsünü güncelleyip yeniden deneyin.", "The graphics card stopped responding several times, so Better is closing.\n\nUpdate the graphics driver and try again."));
            MessageBoxW(None, util::pcw(&t), w!("Better"), MB_ICONERROR);
        },
    }
    guvenli::quit(0);
}
fn cursor(a: &App) {
    let hide = a.chrome <= 0.01 && a.moved.elapsed() > Duration::from_millis(2100) && (a.full || a.video);
    let id = if hide {
        None
    } else if a.picking || a.brush() != studyo::Brush::None && a.hit(a.mouse).is_some_and(|h| h.act == Act::Canvas) {
        Some(IDC_CROSS)
    } else if a.crop.is_some() && a.hit(a.mouse).is_some_and(|h| h.act == Act::Canvas) {
        let e = if let Drag::Crop { edge, .. } = a.drag { edge } else { a.crop_hit(a.mouse) };
        Some(match e {
            16 => IDC_SIZEALL,
            3 | 12 => IDC_SIZENWSE,
            6 | 9 => IDC_SIZENESW,
            1 | 4 => IDC_SIZEWE,
            2 | 8 => IDC_SIZENS,
            _ => IDC_ARROW,
        })
    } else if a.hover == Some(Act::Search) {
        Some(IDC_IBEAM)
    } else {
        Some(IDC_ARROW)
    };
    unsafe {
        SetCursor(id.and_then(|i| LoadCursorW(None, i).ok()).unwrap_or_default());
    }
}
fn is_max(h: HWND) -> bool {
    unsafe { IsZoomed(h).as_bool() }
}
fn toggle_full(h: HWND) {
    let on = app(|a| {
        a.full = !a.full;
        a.moved = Instant::now();
        a.full
    });
    unsafe {
        match on {
            Some(true) => {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut p);
                PLACE.with(|c| c.set(Some(p)));
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
                let s = GetWindowLongPtrW(h, GWL_STYLE);
                SetWindowLongPtrW(h, GWL_STYLE, s & !(WS_OVERLAPPEDWINDOW.0 as isize) | WS_POPUP.0 as isize);
                let m = mi.rcMonitor;
                let _ = SetWindowPos(h, HWND_TOP, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
            }
            Some(false) => {
                let s = GetWindowLongPtrW(h, GWL_STYLE);
                SetWindowLongPtrW(h, GWL_STYLE, s & !(WS_POPUP.0 as isize) | WS_OVERLAPPEDWINDOW.0 as isize);
                if let Some(p) = PLACE.with(|c| c.take()) {
                    let _ = SetWindowPlacement(h, &p);
                }
                let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
            None => {}
        }
    }
}
/// Uygulamanın istediği pencere işlemleri, durum serbestken yapılır.
fn wants(h: HWND) {
    if app(|a| std::mem::take(&mut a.shy) != a.quit_after) == Some(true) {
        let on = app(|a| {
            a.shy = a.quit_after;
            a.shy
        });
        unsafe {
            let _ = ShowWindow(h, if on == Some(true) { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
    } else {
        app(|a| a.shy = a.quit_after);
    }
    let Some((q, mi, ma, fu)) = app(|a| (a.quit, std::mem::take(&mut a.want_min), std::mem::take(&mut a.want_max), std::mem::take(&mut a.want_full))) else { return };
    unsafe {
        if q {
            let _ = DestroyWindow(h);
        } else if mi {
            let _ = ShowWindow(h, SW_MINIMIZE);
        } else if fu || ma && app(|a| a.full) == Some(true) {
            toggle_full(h);
        } else if ma {
            let _ = ShowWindow(h, if is_max(h) { SW_RESTORE } else { SW_MAXIMIZE });
        }
    }
}
fn pt(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32)
}
fn dip(p: (i32, i32), a: &App) -> (f32, f32) {
    (p.0 as f32 / a.g.scale, p.1 as f32 / a.g.scale)
}
/// Kalem iletisi. Ele alındıysa Windows ayrıca fare iletisi üretmez.
fn pen(h: HWND, m: u32, wp: WPARAM, a: &mut App) -> bool {
    use windows::Win32::UI::Input::Pointer::*;
    let id = wp.0 as u32 & 0xFFFF;
    let mut kind = POINTER_INPUT_TYPE::default();
    if !(a.drawing() || a.dr.pen.is_some()) || unsafe { GetPointerType(id, &mut kind) }.is_err() || kind != PT_PEN {
        return false;
    }
    // İki ileti arasında kaçan ara noktalar da alınır; hızlı çizgi köşeli olmaz.
    let mut v = [POINTER_PEN_INFO::default(); 64];
    let mut n = v.len() as u32;
    if unsafe { GetPointerPenInfoHistory(id, &mut n, Some(v.as_mut_ptr())) }.is_err() || n == 0 {
        return false;
    }
    // Yandaki düğme sağ tıklamadır; onu Windows çevirir.
    if v[0].penFlags & PEN_FLAG_BARREL != 0 && a.dr.pen.is_none() {
        return false;
    }
    a.mods = unsafe { (GetKeyState(VK_CONTROL.0 as i32) < 0, GetKeyState(VK_SHIFT.0 as i32) < 0) };
    let last = if m == WM_POINTERUPDATE { (n as usize).min(v.len()) } else { 1 };
    // Geçmiş yeniden eskiye sıralıdır.
    for q in v[..last].iter().rev() {
        let mut p = q.pointerInfo.ptPixelLocation;
        let _ = unsafe { ScreenToClient(h, &mut p) };
        let (x, y) = dip((p.x, p.y), a);
        let force = if q.penMask & PEN_MASK_PRESSURE != 0 { q.pressure as f32 / 1024.0 } else { cizim::REST };
        if m != WM_POINTERUP && q.pointerInfo.pointerFlags.0 & POINTER_FLAG_INCONTACT.0 != 0 {
            a.dr.pen = Some((force.clamp(0.0, 1.0), q.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0));
        }
        match m {
            WM_POINTERDOWN => a.mouse_down(x, y),
            WM_POINTERUP => {
                a.mouse_up(x, y);
                a.dr.pen = None;
            }
            _ => a.mouse_move(x, y),
        }
    }
    true
}
fn client(h: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = pt(l);
    let mut p = POINT { x, y };
    unsafe {
        let _ = ScreenToClient(h, &mut p);
    }
    (p.x, p.y)
}
fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = handle(h, m, wp, lp);
    if matches!(m, WM_LBUTTONUP | WM_KEYDOWN | WM_NCLBUTTONUP | WM_LBUTTONDBLCLK | WM_APPCOMMAND | WM_CLOSE) || m == pad::WM_PAD {
        wants(h);
    }
    r.unwrap_or_else(|| DefWindowProcW(h, m, wp, lp))
}
unsafe fn handle(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let ok = Some(LRESULT(0));
    match m {
        WM_NCCALCSIZE if wp.0 != 0 => {
            // Başlık çubuğunu kendimiz çizeriz; büyütülmüşken taşan kenar geri alınır.
            if is_max(h) {
                let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                let d = GetDpiForWindow(h);
                let b = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                let (x, y) = (GetSystemMetricsForDpi(SM_CXFRAME, d) + b, GetSystemMetricsForDpi(SM_CYFRAME, d) + b);
                let r = &mut p.rgrc[0];
                r.left += x;
                r.right -= x;
                r.top += y;
                r.bottom -= y;
                let mut ab = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
                if SHAppBarMessage(ABM_GETSTATE, &mut ab) as u32 & ABS_AUTOHIDE != 0 {
                    r.bottom -= 2; // gizlenen görev çubuğu fareyle açılabilsin
                }
            }
            return ok;
        }
        WM_NCHITTEST => {
            let p = client(h, lp);
            let mut c = RECT::default();
            let _ = GetClientRect(h, &mut c);
            let hit = app(|a| {
                let e = (6.0 * a.g.scale) as i32;
                if !a.full && !is_max(h) {
                    let (l, r, t, b) = (p.0 < e, p.0 >= c.right - e, p.1 < e, p.1 >= c.bottom - e);
                    let z = match (l, r, t, b) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, ..) => HTLEFT,
                        (_, true, ..) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => HTCLIENT,
                    };
                    if z != HTCLIENT {
                        return z;
                    }
                }
                let q = dip(p, a);
                match a.hit(q).map(|h| &h.act) {
                    Some(Act::Caption) if !a.full && a.menu.is_none() => HTCAPTION,
                    // Windows 11 yerleşim önerileri bu değere bakar.
                    Some(Act::Max) if !a.full => HTMAXBUTTON,
                    _ => HTCLIENT,
                }
            });
            return Some(LRESULT(hit.unwrap_or(HTCLIENT) as isize));
        }
        WM_NCMOUSEMOVE => {
            let p = client(h, lp);
            app(|a| {
                let q = dip(p, a);
                a.mouse_move(q.0, q.1)
            });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            dirty();
            if wp.0 as u32 == HTMAXBUTTON {
                return ok;
            }
        }
        WM_NCLBUTTONDOWN if wp.0 as u32 == HTMAXBUTTON => {
            app(|a| a.press = Some(Act::Max));
            dirty();
            return ok;
        }
        WM_NCLBUTTONUP if wp.0 as u32 == HTMAXBUTTON => {
            app(|a| {
                if a.press.take() == Some(Act::Max) {
                    a.want_max = true;
                }
            });
            dirty();
            return ok;
        }
        WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
            app(|a| {
                a.inside = false;
                a.hover = None;
            });
            dirty();
        }
        // Pencere başka çözünürlükte bir ekrana geçti ya da ekranın çözünürlüğü değişti.
        WM_MOVE | WM_DISPLAYCHANGE => {
            let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize;
            app(|a| {
                a.set_mon(monitor_size(h));
                if a.mon_at != mon || m == WM_DISPLAYCHANGE {
                    a.mon_at = mon;
                    a.ask_profile();
                }
            });
        }
        // Başka pencereye geçilirken yazılır: program çökse de ayarlar kaybolmaz.
        WM_ACTIVATEAPP if wp.0 == 0 => {
            app(|a| a.told &= a.st.save().is_err()); // yazılamazsa çıkışta yeniden denenir
        }
        WM_NCACTIVATE => return Some(LRESULT(1)), // klasik kenarlık çizilmesin
        WM_ERASEBKGND => return Some(LRESULT(1)),
        WM_PAINT => {
            let _ = ValidateRect(h, None);
            dirty();
            return ok;
        }
        WM_SIZE => {
            if wp.0 as u32 != SIZE_MINIMIZED {
                let (w, hh) = ((lp.0 & 0xFFFF) as u32, (lp.0 >> 16 & 0xFFFF) as u32);
                let e = app(|a| {
                    a.zoomed = wp.0 as u32 == SIZE_MAXIMIZED;
                    a.minimized = false;
                    let s = GetDpiForWindow(h) as f32 / 96.0;
                    let e = a.g.resize(w, hh, s).is_err();
                    a.p.resize(w, hh);
                    a.v.snap_if_fit();
                    e
                });
                if e == Some(true) {
                    restart();
                }
                if e.is_some() && IsWindowVisible(h).as_bool() {
                    paint();
                }
            } else {
                app(|a| a.minimized = true);
            }
            return ok;
        }
        WM_GETMINMAXINFO => {
            let i = &mut *(lp.0 as *mut MINMAXINFO);
            let s = GetDpiForWindow(h).max(96) as i32;
            i.ptMinTrackSize = POINT { x: 520 * s / 96, y: 380 * s / 96 };
            return ok;
        }
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            dirty();
            return ok;
        }
        // Kenardan boyutlandırırken Windows kendi döngüsünü çalıştırır; kareleri zamanlayıcı üretir.
        WM_ENTERSIZEMOVE => {
            SetTimer(h, 1, 15, None);
        }
        WM_EXITSIZEMOVE => {
            let _ = KillTimer(h, 1);
        }
        WM_TIMER => {
            if DIRTY.with(|d| d.get()) {
                paint();
            }
            return ok;
        }
        WM_MSG => {
            app(|a| a.drain());
            dirty();
            return ok;
        }
        WM_MPV => {
            match app(|a| (a.on_player(), a.chrome > 0.0 || a.panel.is_some())) {
                Some((true, _)) => dirty(),
                Some((_, true)) => SOFT.with(|s| s.set(true)),
                _ => {}
            }
            return ok;
        }
        // Basınçlı kalem: çizim bölümünde kalemi doğrudan okuruz; başka yerde Windows fareye çevirir.
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            if app(|a| pen(h, m, wp, a)).unwrap_or(false) {
                dirty();
                return ok;
            }
        }
        WM_MOUSEMOVE => {
            app(|a| {
                let q = dip(pt(lp), a);
                if a.drag == Drag::Draw {
                    a.mods.1 = wp.0 & 4 != 0;
                }
                a.mouse_move(q.0, q.1)
            });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            dirty();
            return ok;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            app(|a| {
                let q = dip(pt(lp), a);
                a.mods = (wp.0 & 8 != 0, wp.0 & 4 != 0);
                if m == WM_LBUTTONDOWN { a.mouse_down(q.0, q.1) } else { a.double(q.0, q.1) }
            });
            dirty();
            return ok;
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            app(|a| {
                let q = dip(pt(lp), a);
                a.mouse_up(q.0, q.1)
            });
            dirty();
            return ok;
        }
        WM_RBUTTONUP => {
            app(|a| {
                let q = dip(pt(lp), a);
                a.mouse_move(q.0, q.1);
                a.context();
            });
            dirty();
            return ok;
        }
        // Farenin yan tuşları: önceki ve sonraki
        WM_XBUTTONUP => {
            let b = wp.0 >> 16 & 0xFFFF;
            app(|a| {
                if a.screen == Screen::View { a.act(if b == 1 { Act::Prev } else { Act::Next }) } else if b == 1 { a.back() }
            });
            dirty();
            return Some(LRESULT(1));
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let d = (wp.0 >> 16 & 0xFFFF) as i16 as f32 / 120.0;
            app(|a| a.wheel(d, wp.0 & 8 != 0, m == WM_MOUSEHWHEEL));
            dirty();
            return ok;
        }
        WM_GESTURE => {
            let g = HGESTUREINFO(lp.0 as *mut _);
            let mut i = GESTUREINFO { cbSize: size_of::<GESTUREINFO>() as u32, ..Default::default() };
            if GetGestureInfo(g, &mut i).is_ok() && i.dwID == GID_ZOOM.0 {
                let d = i.ullArguments as f32;
                let old = PINCH.with(|p| p.replace(d));
                if i.dwFlags & GF_BEGIN == 0 && old > 0.0 {
                    let mut p = POINT { x: i.ptsLocation.x as i32, y: i.ptsLocation.y as i32 };
                    let _ = ScreenToClient(h, &mut p);
                    app(|a| {
                        let q = dip((p.x, p.y), a);
                        a.zoom_at(d / old, q)
                    });
                    dirty();
                }
                let _ = CloseGestureInfoHandle(g);
                return ok;
            }
        }
        WM_SYSKEYDOWN if wp.0 as u16 == VK_RETURN.0 => {
            app(|a| a.want_full = true);
            wants(h);
            return ok;
        }
        WM_KEYDOWN => {
            app(|a| {
                let before = (a.screen, a.url.is_some());
                let foc = a.kf.is_some();
                a.moved_by_key();
                a.key(wp.0 as u16, down(VK_CONTROL), down(VK_SHIFT));
                // Ekranı değiştiren tuşun harfi arama kutusuna düşmesin.
                EAT.with(|e| e.set(before != (a.screen, a.url.is_some()) || foc && matches!(wp.0, 0x0D | 0x20) || wp.0 == 0x09));
            });
            dirty();
            return ok;
        }
        WM_CHAR => {
            if !EAT.with(|e| e.replace(false)) {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    app(|a| a.char(c));
                    dirty();
                }
            }
            return ok;
        }
        pad::WM_PAD => {
            app(|a| a.pad(wp.0 as u32));
            dirty();
            return ok;
        }
        WM_APPCOMMAND => {
            let c = (lp.0 >> 16 & 0xFFF) as u32;
            // Klavyedeki ortam tuşları (APPCOMMAND_* değerleri)
            let a = match c {
                14 | 46 | 47 => Act::Play,
                11 => Act::Next,
                12 => Act::Prev,
                1 => Act::Back,
                _ => return None,
            };
            app(|x| x.media_key(0, a));
            dirty();
            return Some(LRESULT(1));
        }
        WM_DROPFILES => {
            let d = HDROP(wp.0 as *mut _);
            let n = DragQueryFileW(d, u32::MAX, None);
            let v: Vec<PathBuf> = (0..n)
                .map(|i| {
                    let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                    let l = DragQueryFileW(d, i, Some(&mut b)) as usize;
                    PathBuf::from(String::from_utf16_lossy(&b[..l]))
                })
                .collect();
            DragFinish(d);
            app(|a| a.dropped(v));
            let _ = SetForegroundWindow(h);
            dirty();
            return ok;
        }
        WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT => {
            app(|a| cursor(a));
            return Some(LRESULT(1));
        }
        WM_GETOBJECT => {
            let l = erisim::object(h, wp, lp);
            if l.is_some() {
                dirty();
            }
            return l;
        }
        erisim::WM_ERISIM => {
            app(|a| a.erisim(wp.0 as i32, lp.0));
            wants(h);
            dirty();
            return ok;
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            app(|a| a.apply_theme());
            dirty();
        }
        // Sınama: gizli pencereye adıyla komut verir (fare ve klavye kullanılmaz).
        #[cfg(feature = "arac")]
        WM_COPYDATA => {
            let d = &*(lp.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
            let s = String::from_utf8_lossy(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).into_owned();
            let r = app(|a| a.test_command(&s)).unwrap_or(-1);
            dirty();
            wants(h);
            return Some(LRESULT(r));
        }
        WM_CLOSE => {
            app(|a| a.try_quit());
            dirty();
            return ok;
        }
        // Bilgisayar kapanırken süren dönüştürme sessizce kesilmesin; Windows nedeni gösterir.
        WM_QUERYENDSESSION => {
            let busy = app(|a| !a.jobs.is_empty()) == Some(true);
            if busy {
                let _ = windows::Win32::System::Shutdown::ShutdownBlockReasonCreate(h, if crate::dil::en() { w!("A file is being converted or saved") } else { w!("Bir dosya dönüştürülüyor ya da kaydediliyor") });
            }
            return Some(LRESULT(!busy as isize));
        }
        WM_ENDSESSION if wp.0 != 0 => {
            app(|a| a.closing());
            wind_up();
            return ok;
        }
        WM_DESTROY => {
            erisim::gone(h);
            HWND_UI.store(0, Ordering::Release);
            let full = PLACE.with(|c| c.take());
            app(|a| {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut p);
                let p = full.unwrap_or(p);
                let r = p.rcNormalPosition;
                for (k, v) in [("pencere_x", r.left), ("pencere_y", r.top), ("pencere_w", r.right - r.left), ("pencere_h", r.bottom - r.top)] {
                    a.st.set(k, v);
                }
                a.st.set("pencere_buyuk", (p.showCmd == SW_SHOWMAXIMIZED.0 as u32) as u8);
                a.closing();
            });
            PostQuitMessage(0);
            return ok;
        }
        _ => {}
    }
    None
}

fn main() {
    let t0 = Instant::now();
    #[cfg(feature = "arac")]
    if dev::run() {
        return;
    }
    // Sınama derlemesi, yanlış yazılmış bir komutla bile ekranda pencere açmaz ve gerçek ayarlara yazmaz.
    #[cfg(feature = "arac")]
    if ["BETTER_ARKADA", "BETTER_AYAR", "BETTER_KITAPLIK", "BETTER_KAYIT"].iter().any(|k| std::env::var_os(k).is_none()) {
        eprintln!("Bilinmeyen komut. Pencere için BETTER_ARKADA, BETTER_AYAR, BETTER_KITAPLIK ve BETTER_KAYIT gerekir.");
        std::process::exit(2);
    }
    if kur::run() {
        return;
    }
    if std::env::var_os("BETTER_OLCUM").is_none() {
        std::panic::set_hook(Box::new(|_| {})); // bozuk dosyalar arka planda yakalanır
    }
    // Göreli yollar çözüldükten sonra çalışma klasörü Windows'un kendi klasörüne alınır: açılan dosyanın
    // klasöründen kitaplık ya da program yüklenmez, o klasör silinebilir ve disk çıkarılabilir kalır.
    let files: Vec<String> = std::env::args().skip(1).map(|a| if items::is_url(&a) { a } else { std::path::absolute(&a).map_or(a, |p| p.to_string_lossy().into_owned()) }).collect();
    shell::safe_folder();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let st = util::Settings::load();
        dil::set(st.num("dil", 0.0) as u8);
        let num = |k: &str| st.num(k, -1.0) as i32;
        // Son konum hâlâ bir ekrandaysa oraya, değilse imlecin bulunduğu ekrana.
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let (mut w, mut h) = (num("pencere_w"), num("pencere_h"));
        let saved = w >= 400 && h >= 300;
        let mut mon = HMONITOR::default();
        if saved {
            mon = MonitorFromPoint(POINT { x: num("pencere_x") + w / 2, y: num("pencere_y") + 30 }, MONITOR_DEFAULTTONULL);
        }
        let placed = !mon.is_invalid();
        if !placed {
            mon = MonitorFromPoint(c, MONITOR_DEFAULTTOPRIMARY);
        }
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (full, work) = (mi.rcMonitor, mi.rcWork);
        let size = ((full.right - full.left).max(640) as u32, (full.bottom - full.top).max(480) as u32);

        // Dosya, pencere ve ekran kartı hazırlanırken çözülmeye başlar.
        let (stx, rx) = std::sync::mpsc::channel();
        let tx = Tx(stx);
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let pool = Pool::images(cores);
        let first = files.first().filter(|_| files.len() == 1).map(PathBuf::from).and_then(|p| std::path::absolute(p).ok()).filter(|p| p.is_file() && formats::kind_at(p).is_image());
        let early = first.map(|p| decode::Req { max: Some(size), ..decode::Req::open(&p) });
        if let Some(rq) = early.clone() {
            let (tx, tag) = (tx.clone(), hash(&rq));
            pool.push(1000, tag, move || {
                let r = load(&rq);
                tx.send(Msg::Image(rq, 0, r));
            });
        }
        std::thread::spawn(|| {
            let _ = gfx::d3d();
        });

        let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hIcon: LoadIconW(inst, windows::core::PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("BetterPencere"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let (mut x, mut y) = (num("pencere_x"), num("pencere_y"));
        if !saved || !placed {
            (w, h) = ((1240 * dx as i32 / 96).min(ww * 9 / 10), (820 * dy as i32 / 96).min(wh * 9 / 10));
            (x, y) = (work.left + (ww - w) / 2, work.top + (wh - h) / 2);
        }
        let mut ex = WS_EX_NOREDIRECTIONBITMAP;
        if util::hidden() {
            (x, y) = (util::OFF, util::OFF);
            ex |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        }
        let hwnd = CreateWindowExW(ex, w!("BetterPencere"), w!("Better"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, inst, None).expect("CreateWindowExW");
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as *const _, 4);
        DragAcceptFiles(hwnd, true);
        log(t0, "pencere oluştu");

        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let dark = shell::system_dark();
        let g = match gfx::Gfx::new(hwnd, (rc.right).max(1) as u32, (rc.bottom).max(1) as u32, GetDpiForWindow(hwnd) as f32 / 96.0, dark) {
            Ok(g) => g,
            Err(e) => {
                let t = util::wide(&crate::trf!("Ekran kartı başlatılamadı.\n\n{}", "The graphics card couldn't be started.\n\n{}", e.message()));
                MessageBoxW(hwnd, util::pcw(&t), w!("Better"), MB_ICONERROR);
                return;
            }
        };
        log(t0, "Direct2D hazır");
        let big = st.num("pencere_buyuk", 0.0) > 0.0;
        let mut a = App::new(hwnd, g, tx, rx, pool, st, size);
        HWND_UI.store(hwnd.0 as isize, Ordering::Release);
        a.apply_theme();
        if let Some(rq) = early.clone() {
            a.adopt(rq);
        }
        match files.len() {
            0 => a.go_home(),
            1 => a.open_path(&PathBuf::from(&files[0])),
            _ => a.dropped(files.iter().map(PathBuf::from).collect()),
        }
        // Görüntü çok kısa sürede hazır olacaksa ilk kare onunla açılsın.
        if early.is_some() {
            let until = Instant::now() + Duration::from_millis(90);
            while a.cur().is_none() && Instant::now() < until {
                a.drain();
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        a.drain();
        a.update_startup();
        APP.with(|c| *c.borrow_mut() = Some(a));
        paint();
        let _ = ShowWindow(hwnd, if util::hidden() { SW_SHOWNOACTIVATE } else if big { SW_SHOWMAXIMIZED } else { SW_SHOW });
        if !util::hidden() {
            let _ = SetForegroundWindow(hwnd);
        }
        log(t0, &format!("pencere görünür, görüntü hazır: {}", app(|a| a.cur().is_some()).unwrap_or(false)));
        // Kayıt, ilk görüntü ekrana geldikten sonra arka planda yapılır; açılışı yavaşlatmaz.
        std::thread::spawn(shell::ensure_registered);
        app(|a| {
            a.mon_at = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize;
            a.ask_profile();
        });
        pad::start();
        run(hwnd, t0);
    }
    APP.with(|a| match a.borrow_mut().take() {
        Some(mut a) => {
            // mpv kapanışı pencere kapandıktan sonra; kullanıcı beklemez.
            a.p.mpv.take();
            a.p.tidy();
            guvenli::finish();
            a.last_moves();
        }
        None => guvenli::finish(),
    });
    guvenli::quit(0);
}

fn monitor_size(h: HWND) -> (u32, u32) {
    unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        ((mi.rcMonitor.right - mi.rcMonitor.left).max(640) as u32, (mi.rcMonitor.bottom - mi.rcMonitor.top).max(480) as u32)
    }
}

fn run(hwnd: HWND, t0: Instant) {
    let mut last = Instant::now();
    let mut awake = false;
    let mut logged = false;
    loop {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            wants(hwnd);
            let Some((play, mini, wake)) = app(|a| (a.video && a.shown && !a.p.flag("pause") && a.p.has_picture(), a.minimized, a.next_wake())) else { continue };
            if play != awake {
                // Film oynarken ekran kararmasın.
                awake = play;
                SetThreadExecutionState(if play { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
            }
            if !logged && app(|a| a.cur().is_some() || a.shown).unwrap_or(false) {
                logged = true;
                log(t0, "ilk içerik hazır");
            }
            let now = Instant::now();
            // Yalnızca zaman çubuğu değiştiyse saniyede 20 kare yeter.
            let soft = SOFT.with(|s| s.get());
            let soft_at = last + Duration::from_millis(50);
            if !mini && (DIRTY.with(|d| d.get()) || soft && now >= soft_at) {
                paint();
                last = Instant::now();
                continue;
            }
            let mut t = if mini { None } else { wake };
            if soft && !mini {
                let s = soft_at.saturating_duration_since(now);
                t = Some(t.map_or(s, |x| x.min(s)));
            }
            let ms = t.map_or(u32::MAX, |d| d.as_millis().min(60_000) as u32 + 1);
            if MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_TIMEOUT && !mini {
                dirty();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Aygıt kaybında program geri gelir, ama art arda kayıplarda durur; bir dakika sorunsuz çalışınca hak yenilenir.
    #[test]
    fn device_loss_never_loops() {
        let go = |last: Option<&str>, now| super::reopen_mark(last, now);
        let mut m = go(None, 1000);
        for want in ["1000:1", "1000:2", "1000:3"] {
            assert_eq!(m.as_deref(), Some(want));
            m = go(m.as_deref(), 1010);
        }
        assert_eq!(m, None);
        assert_eq!(go(Some("1000:3"), 1061).as_deref(), Some("1061:1"));
        assert_eq!(go(Some("5000:3"), 1000).as_deref(), Some("1000:1")); // saat geri alınmış
        assert_eq!(go(Some("bozuk"), 1000).as_deref(), Some("1000:1"));
    }
}
