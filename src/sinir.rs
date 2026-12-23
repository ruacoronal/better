//! Çözücülerin uyduğu sınırlar: dosyanın söylediği boyuta körü körüne bellek ayrılmaz,
//! artık gerekmeyen iş ilk uygun yerde bırakılır.
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Vazgeçilen iş; kullanıcıya gösterilmez, sonuç olarak saklanmaz.
pub const GONE: &str = "\u{1}vazgeçildi";
/// Komşu dosya önceden yüklenmeyecek kadar ağır; sırası gelince açılır.
pub const LATER: &str = "\u{1}sonra";
pub const BIG: &str = "Bu görüntü, bilgisayarın boş belleğine sığmayacak kadar büyük.";

thread_local! {
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    static AHEAD: Cell<bool> = const { Cell::new(false) };
}
/// Bu iş parçacığındaki çözümü durdurabilecek işareti bağlar.
pub fn with<T>(stop: &Arc<AtomicBool>, f: impl FnOnce() -> T) -> T {
    STOP.with(|s| *s.borrow_mut() = Some(stop.clone()));
    let r = f();
    STOP.with(|s| *s.borrow_mut() = None);
    r
}
/// Önceden yükleme kipi: sınırlar çok daha dar tutulur.
pub fn ahead<T>(on: bool, f: impl FnOnce() -> T) -> T {
    AHEAD.with(|a| a.set(on));
    let r = f();
    AHEAD.with(|a| a.set(false));
    r
}
pub fn is_ahead() -> bool {
    AHEAD.with(|a| a.get())
}
pub fn check() -> Result<(), String> {
    if STOP.with(|s| s.borrow().as_ref().is_some_and(|s| s.load(Ordering::Relaxed))) { Err(GONE.into()) } else { Ok(()) }
}
#[cfg(test)]
thread_local!(static FREE: Cell<u64> = const { Cell::new(0) });
/// Sınama: bilgisayarda bu kadar boş bellek varmış gibi.
#[cfg(test)]
pub fn with_free<T>(bytes: u64, f: impl FnOnce() -> T) -> T {
    FREE.with(|c| c.set(bytes));
    let r = f();
    FREE.with(|c| c.set(0));
    r
}
/// Tek görüntüye ayrılabilecek en fazla bellek.
pub fn cap() -> u64 {
    use windows::Win32::System::SystemInformation::*;
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let free = if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullAvailPhys.min(m.ullAvailPageFile) } else { 2 << 30 };
    #[cfg(test)]
    let free = Some(FREE.with(|c| c.get())).filter(|n| *n > 0).unwrap_or(free);
    if is_ahead() { (free / 8).min(512 << 20) } else { (free / 10 * 7).min(6 << 30) }
}
/// Bu kadar bellek kullanılacaksa önce sorulur.
pub fn room(bytes: u64) -> Result<(), String> {
    check()?;
    if bytes < 64 << 20 || bytes <= cap() {
        Ok(())
    } else {
        Err(if is_ahead() { LATER } else { BIG }.into())
    }
}
/// w×h×n bayt; taşma "çok büyük" sayılır.
pub fn area(w: impl Into<u64>, h: impl Into<u64>, n: u64) -> u64 {
    w.into().saturating_mul(h.into()).saturating_mul(n)
}
/// Sıfırlanmış bellek. `vec![0; n]` yer bulamazsa programı kapatır; bu yalnızca hata döndürür.
pub fn zeroed(n: u64) -> Result<Vec<u8>, String> {
    room(n)?;
    if n == 0 {
        return Ok(vec![]);
    }
    let l = std::alloc::Layout::array::<u8>(usize::try_from(n).map_err(|_| BIG)?).map_err(|_| BIG)?;
    unsafe {
        let p = std::alloc::alloc_zeroed(l);
        if p.is_null() { Err(BIG.into()) } else { Ok(Vec::from_raw_parts(p, l.size(), l.size())) }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        assert_eq!(zeroed(5).unwrap(), [0; 5]);
        assert_eq!(zeroed(area(300_000u32, 300_000u32, 4)).unwrap_err(), BIG);
        assert_eq!(area(u32::MAX, u32::MAX, 16), u64::MAX);
        assert_eq!(ahead(true, || room(3 << 30)).unwrap_err(), LATER);
        let s = Arc::new(AtomicBool::new(false));
        with(&s, || {
            assert!(check().is_ok());
            s.store(true, Ordering::Relaxed);
            assert_eq!(zeroed(5).unwrap_err(), GONE);
        });
        assert!(check().is_ok());
    }
}
