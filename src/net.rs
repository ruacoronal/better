//! WinHTTP ile basit GET (liste ve kanal logosu indirmek için).
use crate::dil::tr;
use crate::trf;
use crate::util::{pcw, wide};
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn h(p: *mut c_void) -> Result<H, String> {
    if p.is_null() { Err(tr("Bağlantı kurulamadı", "Couldn't connect").into()) } else { Ok(H(p)) }
}
pub fn get(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    get_as(url, limit, "", "")
}
/// Kanalın istediği User-Agent ve Referer ile.
pub fn get_as(url: &str, limit: usize, agent: &str, referer: &str) -> Result<Vec<u8>, String> {
    fetch(url, limit, agent, referer, &|_| true)
}
/// Her parçadan sonra o ana kadar inen boyutu bildirir; `step` false dönerse durur.
pub fn fetch(url: &str, limit: usize, agent: &str, referer: &str, step: &dyn Fn(usize) -> bool) -> Result<Vec<u8>, String> {
    fetch_into(url, limit, agent, referer, &|b| step(b.len()))
}
fn fetch_into(url: &str, limit: usize, agent: &str, referer: &str, step: &dyn Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
    let bad = |_| tr("Sunucuya ulaşılamadı. Adresi ve bağlantınızı denetleyin.", "The server couldn't be reached. Check the address and your connection.").to_string();
    unsafe {
        let u: Vec<u16> = url.trim().encode_utf16().collect();
        let mut c = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, dwExtraInfoLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&u, 0, &mut c).map_err(|_| tr("Adres geçersiz", "Invalid address").to_string())?;
        let host = wide(&String::from_utf16_lossy(std::slice::from_raw_parts(c.lpszHostName.0, c.dwHostNameLength as usize)));
        let path = wide(&String::from_utf16_lossy(std::slice::from_raw_parts(c.lpszUrlPath.0, (c.dwUrlPathLength + c.dwExtraInfoLength) as usize)));
        let refw = wide(referer);
        let s = h(WinHttpOpen(pcw(&wide(if agent.is_empty() { "Better/1.0" } else { agent })), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 8000, 8000, 12000, 15000);
        let con = h(WinHttpConnect(s.0, pcw(&host), c.nPort, 0))?;
        let fl = if c.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let rq = h(WinHttpOpenRequest(con.0, w!("GET"), pcw(&path), PCWSTR::null(), if referer.is_empty() { PCWSTR::null() } else { pcw(&refw) }, std::ptr::null(), fl))?;
        WinHttpSendRequest(rq.0, None, None, 0, 0, 0).map_err(bad)?;
        WinHttpReceiveResponse(rq.0, std::ptr::null_mut()).map_err(bad)?;
        let (mut code, mut len) = (0u32, 4u32);
        let _ = WinHttpQueryHeaders(rq.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as *mut c_void), &mut len, std::ptr::null_mut());
        if code != 200 {
            return Err(trf!("Sunucu isteği reddetti (HTTP {code})", "The server refused the request (HTTP {code})"));
        }
        let mut out = vec![];
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(rq.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n).map_err(bad)?;
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > limit {
                return Err(tr("Dosya beklenenden büyük", "The file is larger than expected").into());
            }
            if !step(&out) {
                return Err(tr("İndirme durduruldu", "Download stopped").into());
            }
        }
    }
}
/// Dosyanın yalnızca başını okur.
#[cfg(feature = "arac")]
pub fn head(url: &str, n: usize) -> Result<Vec<u8>, String> {
    let o = std::cell::RefCell::new(vec![]);
    match fetch_into(url, usize::MAX, "", "", &|b| {
        *o.borrow_mut() = b.to_vec();
        b.len() < n
    }) {
        Err(e) if o.borrow().is_empty() => Err(e),
        _ => Ok(o.into_inner()),
    }
}
