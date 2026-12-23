//! Çizgi roman arşivleri (CBZ, CBR, CB7, CBT) ve içinde hazır önizleme taşıyan çizim dosyaları.
//! Windows'un kendi arşiv kitaplığı (tar.exe'nin de kullandığı archiveint.dll) çağrılır; dosyalar diske açılmaz.
use crate::dil::tr;
use crate::decode::Res;
use crate::formats::{kind_of, Kind};
use crate::sinir::check;
use crate::util::{pcw, wpath};
use std::ffi::{c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use windows::core::{s, w, PCSTR};
use windows::Win32::System::LibraryLoader::*;

type P = *mut c_void;
struct Api {
    new: unsafe extern "C" fn() -> P,
    /// Açılan arşiv ve sıkıştırma türleri.
    kinds: Vec<unsafe extern "C" fn(P) -> c_int>,
    open: unsafe extern "C" fn(P, *const u16, usize) -> c_int,
    next: unsafe extern "C" fn(P, *mut P) -> c_int,
    name: unsafe extern "C" fn(P) -> *const u16,
    data: unsafe extern "C" fn(P, *mut u8, usize) -> isize,
    free: unsafe extern "C" fn(P) -> c_int,
}
fn api() -> Res<&'static Api> {
    static A: OnceLock<Option<Api>> = OnceLock::new();
    A.get_or_init(|| unsafe {
        let l = LoadLibraryExW(w!("archiveint.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f = |n: PCSTR| GetProcAddress(l, n);
        Some(Api {
            new: std::mem::transmute(f(s!("archive_read_new"))?),
            // Hepsini açan işlev kullanılmaz: lrzip, grzip ve lzop süzgeçleri bilgisayardaki bir programı çalıştırır, mtree başka dosyaları okur.
            kinds: [
                s!("archive_read_support_format_zip"), s!("archive_read_support_format_rar"), s!("archive_read_support_format_rar5"), s!("archive_read_support_format_7zip"), s!("archive_read_support_format_tar"),
                s!("archive_read_support_filter_gzip"), s!("archive_read_support_filter_bzip2"), s!("archive_read_support_filter_xz"), s!("archive_read_support_filter_zstd"),
            ]
            .into_iter()
            .filter_map(|n| Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(P) -> c_int>(f(n)?)))
            .collect(),
            open: std::mem::transmute(f(s!("archive_read_open_filename_w"))?),
            next: std::mem::transmute(f(s!("archive_read_next_header"))?),
            name: std::mem::transmute(f(s!("archive_entry_pathname_w"))?),
            data: std::mem::transmute(f(s!("archive_read_data"))?),
            free: std::mem::transmute(f(s!("archive_read_free"))?),
        })
    })
    .as_ref()
    .ok_or_else(|| tr("Bu Windows sürümünde arşiv desteği yok", "This version of Windows has no archive support").to_string())
}
const BAD: &str = "Arşiv bozuk ya da desteklenmiyor.";
/// Arşivi baştan sona gezer; `f` bir öğe için `true` derse içeriği okunup döndürülür.
fn walk(p: &Path, mut f: impl FnMut(&str) -> bool) -> Res<Option<Vec<u8>>> {
    // Boş belleğe sığmayacak sayfa hiç okunmaz.
    let max = crate::sinir::cap().min(512 << 20) as usize;
    let a = api()?;
    struct Free(P, &'static Api);
    impl Drop for Free {
        fn drop(&mut self) {
            unsafe { (self.1.free)(self.0) };
        }
    }
    unsafe {
        let h = (a.new)();
        if h.is_null() {
            return Err(crate::dil::late(BAD).into());
        }
        let _g = Free(h, a);
        for k in &a.kinds {
            k(h);
        }
        if (a.open)(h, pcw(&wpath(p)).0, 1 << 16) != 0 {
            return Err(if p.exists() { crate::dil::late(BAD) } else { tr("Dosya bulunamadı", "File not found") }.into());
        }
        let mut e: P = std::ptr::null_mut();
        for i in 0..50_000 {
            check()?;
            match (a.next)(h, &mut e) {
                0 | -20 => {} // tamam, uyarı
                1 => return Ok(None),
                _ if i == 0 => return Err(crate::dil::late(BAD).into()),
                _ => return Ok(None), // sonu eksik arşivin açılan kısmı kullanılır
            }
            let n = (a.name)(e);
            if n.is_null() {
                continue;
            }
            let n = windows::core::PCWSTR(n).to_string().unwrap_or_default();
            if !f(&n) {
                continue;
            }
            let (mut o, mut b): (Vec<u8>, _) = (vec![], vec![0u8; 256 << 10]);
            loop {
                check()?;
                match (a.data)(h, b.as_mut_ptr(), b.len()) {
                    0 => return Ok(Some(o)),
                    k if k > 0 && o.len() + k as usize <= max && o.try_reserve(k as usize).is_ok() => o.extend_from_slice(&b[..k as usize]),
                    k if k > 0 && crate::sinir::is_ahead() => return Err(crate::sinir::LATER.into()),
                    k if k > 0 => return Err(tr("Arşivdeki dosya çok büyük.", "A file in the archive is too large.").into()),
                    _ => return Err(tr("Bu sayfa okunamadı. Arşiv bozuk ya da parola korumalı olabilir.", "This page couldn't be read. The archive may be damaged or password-protected.").into()),
                }
            }
        }
        Ok(None)
    }
}
struct Open {
    path: PathBuf,
    time: Option<SystemTime>,
    names: Vec<String>,
}
static OPEN: Mutex<Vec<Open>> = Mutex::new(vec![]);
/// Arşivdeki sayfalar, adlarına göre doğal sırada.
fn pages(p: &Path) -> Res<Vec<String>> {
    let time = std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut g = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(o) = g.iter().find(|o| o.path == p && o.time == time) {
        return Ok(o.names.clone());
    }
    let mut v = vec![];
    walk(p, |n| {
        if n.len() < 4096 && is_page(n) {
            v.push(n.to_string());
        }
        false
    })?;
    v.sort_by(|a, b| crate::items::natural(Path::new(a), Path::new(b)));
    g.retain(|o| o.path != p);
    if g.len() >= 4 {
        g.remove(0);
    }
    g.push(Open { path: p.into(), time, names: v.clone() });
    Ok(v)
}
fn is_page(n: &str) -> bool {
    let file = n.rsplit(['/', '\\']).next().unwrap_or(n);
    let k = kind_of(Path::new(file));
    !n.starts_with("__MACOSX") && !file.starts_with('.') && k.is_image() && !matches!(k, Kind::Pdf | Kind::Svg | Kind::Comic | Kind::Paint | Kind::Meta | Kind::Psd | Kind::Raw)
}
/// Sayfanın dosya adı, içeriği, sayfa numarası ve toplamı.
pub fn page(p: &Path, n: u32) -> Res<(String, Vec<u8>, u32, u32)> {
    let v = pages(p)?;
    if v.is_empty() {
        return Err(tr("Bu arşivde görüntü yok.", "There are no images in this archive.").into());
    }
    let i = if n == u32::MAX { 0 } else { n.min(v.len() as u32 - 1) };
    let want = &v[i as usize];
    let b = walk(p, |n| n == want)?.ok_or(crate::dil::late(BAD))?;
    Ok((want.clone(), b, i, v.len() as u32))
}
/// Çizim programlarının dosyaya koyduğu hazır görüntü; en iyisi önce.
pub fn preview(p: &Path) -> Res<Vec<u8>> {
    const NAMES: [&str; 7] = ["mergedimage.png", "QuickLook/Preview.png", "preview.png", "previews/preview.png", "Thumbnails/thumbnail.png", "QuickLook/Thumbnail.png", "QuickLook/Thumbnail.jpg"];
    let mut has = [false; NAMES.len()];
    walk(p, |n| {
        if let Some(i) = NAMES.iter().position(|x| x.eq_ignore_ascii_case(n)) {
            has[i] = true;
        }
        false
    })?;
    let i = has.iter().position(|h| *h).ok_or(tr("Bu çizim dosyasında önizleme yok. Çizim programında bir kez kaydedince görünür.", "This drawing has no preview. It will appear after you save it once in the drawing app."))?;
    walk(p, |n| n.eq_ignore_ascii_case(NAMES[i]))?.ok_or_else(|| crate::dil::late(BAD).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nsayfa";
    fn tar(name: &str, data: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(b"0000644\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].fill(b' ');
        h[156] = b'0';
        h[257..265].copy_from_slice(b"ustar\x0000");
        let s: u32 = h.iter().map(|b| *b as u32).sum();
        h[148..156].copy_from_slice(format!("{s:06o}\0 ").as_bytes());
        h.extend(data);
        h.resize(h.len().div_ceil(512) * 512 + 1024, 0);
        h
    }
    fn uu(d: &[u8]) -> Vec<u8> {
        let mut o = b"begin 644 a.tar\n".to_vec();
        let c = |v: u8| if v == 0 { b'`' } else { v + 32 };
        for l in d.chunks(45) {
            o.push(c(l.len() as u8));
            for t in l.chunks(3) {
                let (a, b, e) = (t[0], *t.get(1).unwrap_or(&0), *t.get(2).unwrap_or(&0));
                o.extend([c(a >> 2), c((a & 3) << 4 | b >> 4), c((b & 15) << 2 | e >> 6), c(e & 63)]);
            }
            o.push(b'\n');
        }
        [o, b"`\nend\n".to_vec()].concat()
    }
    /// Beklenen türler açılır; dış program çalıştıran, başka dosyaları okuyan ya da gereksiz türler hiç denenmez.
    #[test]
    fn only_expected_kinds_are_opened() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("better-arsiv-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let t = tar("s1.png", PNG);
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        gz.write_all(&t).unwrap();
        let mtree = format!("#mtree\n./s1.png type=file contents={}\n", d.join("gizli.png").display().to_string().replace('\\', "/"));
        std::fs::write(d.join("gizli.png"), "başka dosya").unwrap();
        let cpio = [format!("070701{:08X}{:08X}{}{:08X}{}{:08X}{:08X}", 1, 0o100644, "0".repeat(32), PNG.len(), "0".repeat(32), 7, 0).into_bytes(), b"s1.png\0\0\0\0".to_vec(), PNG.to_vec(), vec![0; 3]].concat();
        for (n, b, ok) in [("tar", t.clone(), true), ("tar.gz", gz.finish().unwrap(), true), ("uu", uu(&t), false), ("mtree", mtree.into_bytes(), false), ("cpio", cpio, false), ("lzop", [&b"\x89LZO\0\r\n\x1a\n"[..], &[0; 4000]].concat(), false)] {
            let p = d.join(format!("{}.cbz", n.replace('.', "-")));
            std::fs::write(&p, b).unwrap();
            match (page(&p, 0), ok) {
                (Ok((n, b, 0, 1)), true) => assert_eq!((n.as_str(), &b[..]), ("s1.png", PNG)),
                (Err(_), false) => {}
                (r, _) => panic!("{n}: {:?}", r.map(|r| (r.0, r.1.len()))),
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Komşu sayfa hazırlanırken büyük sayfa belleği doldurmaz, sırası gelince açılır.
    #[test]
    fn page_size_follows_free_memory() {
        use std::io::Write;
        let p = std::env::temp_dir().join(format!("better-buyuk-{}.cbz", std::process::id()));
        // Açılınca `mb` MB sıfır olan küçük bir arşiv
        let make = |mb: usize| {
            let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&p).unwrap(), flate2::Compression::fast());
            let mut h = tar("s1.png", &[]);
            h.truncate(512);
            h[124..136].copy_from_slice(format!("{:011o}\0", mb << 20).as_bytes());
            h[148..156].fill(b' ');
            let s: u32 = h.iter().map(|b| *b as u32).sum();
            h[148..156].copy_from_slice(format!("{s:06o}\0 ").as_bytes());
            gz.write_all(&h).unwrap();
            (0..mb).for_each(|_| gz.write_all(&vec![0; 1 << 20]).unwrap());
            gz.write_all(&[0; 1024]).unwrap();
            gz.finish().unwrap();
        };
        use crate::sinir::{ahead, with_free, LATER};
        make(20);
        let read = |free: u64, early| with_free(free << 20, || ahead(early, || page(&p, 0))).map(|b| b.1.len() >> 20);
        assert_eq!(read(1000, false), Ok(20));
        assert_eq!(read(1000, true), Ok(20));
        assert_eq!(read(60, true).unwrap_err(), LATER); // boş belleğin sekizde biri yetmez
        assert_eq!(read(60, false), Ok(20));
        assert!(read(20, false).unwrap_err().contains("çok büyük"));
        // Bellek ne kadar bol olursa olsun 512 MB'ı aşan sayfa açılmaz
        make(520);
        assert!(read(1 << 20, false).unwrap_err().contains("çok büyük"));
        std::fs::remove_file(p).unwrap();
    }
}
