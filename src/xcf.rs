//! GIMP (XCF) dosyaları: görünen katmanlar normal kipte üst üste konur.
use crate::dil::tr;
use crate::decode::{Info, Pix, Res};
use crate::sinir::{area, check, zeroed};
use std::io::Read;

const BAD: &str = "GIMP dosyası bozuk ya da eksik";
/// Bir dosyada kabul edilen en fazla katman ve iç içe grup yolu uzunluğu (bayt).
const LAYERS: usize = 10_000;
const PATH: usize = 1024;
struct Rd<'a> {
    b: &'a [u8],
    at: usize,
    /// 11. sürümden beri konumlar 64 bit.
    long: bool,
}
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let e = self.at.checked_add(n).filter(|e| *e <= self.b.len()).ok_or(crate::dil::late(BAD))?;
        let s = &self.b[self.at..e];
        self.at = e;
        Ok(s)
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn ptr(&mut self) -> Res<usize> {
        if self.long { Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()) as usize) } else { Ok(self.u32()? as usize) }
    }
    /// Katman listesi. Aynı katmanı yineleyen küçük bir dosya sınırsız bellek isteyebilirdi: her konum bir kez geçer, sayı sınırlıdır.
    fn ptrs(&mut self) -> Res<Vec<usize>> {
        let (mut v, mut seen) = (vec![], std::collections::HashSet::new());
        loop {
            match self.ptr()? {
                0 => return Ok(v),
                p if v.len() < LAYERS && seen.insert(p) => v.push(p),
                _ => return Err(crate::dil::late(BAD).into()),
            }
        }
    }
    fn props(&mut self, mut f: impl FnMut(u32, &'a [u8])) -> Res<()> {
        loop {
            let (t, n) = (self.u32()?, self.u32()? as usize);
            let d = self.take(n)?;
            if t == 0 {
                return Ok(());
            }
            f(t, d);
        }
    }
    /// Ad okunur ama saklanmaz.
    fn skip_text(&mut self) -> Res<()> {
        let n = self.u32()? as usize;
        self.take(n).map(|_| ())
    }
    fn to(&self, at: usize) -> Rd<'a> {
        Rd { b: self.b, at, long: self.long }
    }
}
fn n32(d: &[u8], i: usize) -> u32 {
    d.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()))
}
#[derive(Clone, Copy)]
struct Depth {
    /// Kanal başına bayt.
    n: usize,
    float: bool,
    linear: bool,
}
impl Depth {
    fn of(p: u32) -> Res<Depth> {
        let n = match p / 100 {
            1 => 1,
            2 | 5 => 2,
            3 | 6 => 4,
            _ => return Err(tr("Bu GIMP dosyasının renk derinliği desteklenmiyor", "The color depth of this GIMP file isn't supported").into()),
        };
        Ok(Depth { n, float: p >= 500, linear: p % 100 == 0 })
    }
    /// Kanalı 8 bite indirir; `gamma`: doğrusal renk sRGB'ye çevrilir.
    fn byte(&self, d: &[u8], gamma: bool) -> u8 {
        if self.n == 1 && !gamma {
            return d[0];
        }
        let v = match (self.n, self.float) {
            (1, _) => d[0] as f32 / 255.0,
            (2, false) => u16::from_be_bytes([d[0], d[1]]) as f32 / 65535.0,
            (2, true) => half(u16::from_be_bytes([d[0], d[1]])),
            (_, false) => u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as f32 / u32::MAX as f32,
            _ => f32::from_be_bytes([d[0], d[1], d[2], d[3]]),
        }
        .clamp(0.0, 1.0);
        let v = if !gamma { v } else if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0 + 0.5) as u8
    }
}
fn half(h: u16) -> f32 {
    let (s, e, m) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32);
    s * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}
fn rle(mut s: &[u8], bpp: usize, px: usize, out: &mut [u8]) -> Option<()> {
    let mut next = |n: usize| {
        let v = s.get(..n)?;
        s = &s[n..];
        Some(v)
    };
    for c in 0..bpp {
        let mut i = 0;
        while i < px {
            let op = next(1)?[0] as usize;
            let run = op < 128;
            let n = match op {
                127 | 128 => {
                    let l = next(2)?;
                    l[0] as usize * 256 + l[1] as usize
                }
                0..=126 => op + 1,
                _ => 256 - op,
            }
            .min(px - i);
            if n == 0 {
                return None;
            }
            if run {
                let v = next(1)?[0];
                (i..i + n).for_each(|k| out[k * bpp + c] = v);
            } else {
                next(n)?.iter().enumerate().for_each(|(k, v)| out[(i + k) * bpp + c] = *v);
            }
            i += n;
        }
    }
    Some(())
}
/// Karolardan düz kanal verisi: (en, boy, piksel başına bayt, veri).
fn plane(r: &Rd, at: usize, comp: u8) -> Res<(usize, usize, usize, Vec<u8>)> {
    let mut h = r.to(at);
    let (w, hh, bpp) = (h.u32()? as usize, h.u32()? as usize, h.u32()? as usize);
    let mut l = r.to(h.ptr()?);
    l.take(8)?;
    let (tx, ty) = (w.div_ceil(64), hh.div_ceil(64));
    if bpp == 0 || bpp > 16 || area(tx as u64, ty as u64, 1) > r.b.len() as u64 {
        return Err(crate::dil::late(BAD).into());
    }
    let mut out = zeroed(area(w as u64, hh as u64, bpp as u64))?;
    let mut t = vec![0u8; 64 * 64 * bpp];
    for i in 0..tx * ty {
        if i % 64 == 0 {
            check()?;
        }
        let (x, y) = (i % tx * 64, i / tx * 64);
        let (tw, th) = ((w - x).min(64), (hh - y).min(64));
        let n = tw * th * bpp;
        let src = r.b.get(l.ptr()?..).ok_or(crate::dil::late(BAD))?;
        t.fill(0);
        match comp {
            0 => t[..n].copy_from_slice(src.get(..n).ok_or(crate::dil::late(BAD))?),
            1 => rle(src, bpp, tw * th, &mut t).ok_or(crate::dil::late(BAD))?,
            _ => flate2::read::ZlibDecoder::new(src).read_exact(&mut t[..n]).map_err(|_| crate::dil::late(BAD))?,
        }
        for k in 0..th {
            let o = ((y + k) * w + x) * bpp;
            out[o..o + tw * bpp].copy_from_slice(&t[k * tw * bpp..(k + 1) * tw * bpp]);
        }
    }
    Ok((w, hh, bpp, out))
}
pub fn decode(b: &[u8], info: &mut Info) -> Res<Pix> {
    if !b.starts_with(b"gimp xcf ") || b.len() < 26 {
        return Err(crate::dil::late(BAD).into());
    }
    let ver: u32 = std::str::from_utf8(&b[10..13]).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut r = Rd { b, at: 14, long: ver >= 11 };
    let (w, h, base) = (r.u32()? as usize, r.u32()? as usize, r.u32()?);
    let depth = Depth::of(if ver >= 7 { r.u32()? } else if ver >= 5 { let p = r.u32()?; if p >= 400 { p + 100 } else { p } } else if ver == 4 { [150, 250, 300, 500, 600][r.u32()?.min(4) as usize] } else { 150 })?;
    let (mut comp, mut pal) = (1, &b[..0]);
    r.props(|t, d| match t {
        1 => pal = d.get(4..).unwrap_or(&[]),
        17 => comp = *d.first().unwrap_or(&1),
        _ => {}
    })?;
    if w == 0 || h == 0 {
        return Err(crate::dil::late(BAD).into());
    }
    let mut out = zeroed(area(w as u64, h as u64, 4))?;
    let layers = r.ptrs()?;
    // Grupların görünürlüğü ve saydamlığı altındaki katmanlara geçer; yol: üst öğelerin sıra numaraları.
    let mut groups: Vec<(&[u8], f32)> = vec![];
    let mut list = vec![];
    let mut count = 0;
    for at in layers {
        check()?;
        let mut l = r.to(at);
        l.take(8)?;
        let ty = l.u32()?;
        l.skip_text()?;
        let (mut op, mut vis, mut off, mut group, mut path, mut mask_on) = (1.0f32, true, (0i32, 0i32), false, &b[..0], true);
        l.props(|t, d| match t {
            6 => op = n32(d, 0) as f32 / 255.0,
            33 => op = f32::from_bits(n32(d, 0)),
            8 => vis = n32(d, 0) != 0,
            11 => mask_on = n32(d, 0) != 0,
            15 => off = (n32(d, 0) as i32, n32(d, 1) as i32),
            29 => group = true,
            30 => path = d,
            _ => {}
        })?;
        if path.len() > PATH {
            return Err(crate::dil::late(BAD).into());
        }
        let k = groups.iter().filter(|g| path.len() > g.0.len() && path.starts_with(g.0)).map(|g| g.1).fold(if vis { op.clamp(0.0, 1.0) } else { 0.0 }, |a, b| a * b);
        if group {
            groups.push((path, if vis { op } else { 0.0 }));
            continue;
        }
        count += 1;
        let (px, mask) = (l.ptr()?, l.ptr()?);
        if k > 0.0 {
            list.push((ty, px, if mask_on { mask } else { 0 }, off, k));
        }
    }
    for (ty, at, mask, off, k) in list.into_iter().rev() {
        check()?;
        let (lw, lh, bpp, d) = plane(&r, at, comp)?;
        let ch = [3, 4, 1, 2, 1, 2][ty.min(5) as usize];
        let depth = if ty >= 4 { Depth { n: 1, float: false, linear: false } } else { depth };
        if bpp != ch * depth.n {
            return Err(crate::dil::late(BAD).into());
        }
        let m = if mask > 0 {
            let mut c = r.to(mask);
            c.take(8)?;
            c.skip_text()?;
            c.props(|_, _| {})?;
            Some(plane(&r, c.ptr()?, comp)?).filter(|m| (m.0, m.1) == (lw, lh))
        } else {
            None
        };
        crate::util::par_rows(&mut out, w * 4, |y, row| {
            let sy = y as i64 - off.1 as i64;
            if sy < 0 || sy >= lh as i64 {
                return;
            }
            for (x, o) in row.chunks_exact_mut(4).enumerate() {
                let sx = x as i64 - off.0 as i64;
                if sx < 0 || sx >= lw as i64 {
                    continue;
                }
                let i = sy as usize * lw + sx as usize;
                let p = &d[i * bpp..(i + 1) * bpp];
                let c = |k: usize| depth.byte(&p[k * depth.n..], depth.linear);
                let (bgr, a) = match ty {
                    0 | 1 => ([c(2), c(1), c(0)], (ty == 1).then_some(3)),
                    2 | 3 => ([c(0); 3], (ty == 3).then_some(1)),
                    _ => {
                        let q = pal.get(p[0] as usize * 3..p[0] as usize * 3 + 3).unwrap_or(&[0, 0, 0]);
                        ([q[2], q[1], q[0]], (ty == 5).then_some(1))
                    }
                };
                let mut a = a.map_or(1.0, |j| depth.byte(&p[j * depth.n..], false) as f32 / 255.0) * k;
                if let Some(m) = &m {
                    let dm = Depth { n: m.2, float: depth.float, linear: false };
                    a *= dm.byte(&m.3[i * m.2..], false) as f32 / 255.0;
                }
                for j in 0..3 {
                    o[j] = (bgr[j] as f32 * a + o[j] as f32 * (1.0 - a) + 0.5) as u8;
                }
                o[3] = (255.0 * a + o[3] as f32 * (1.0 - a) + 0.5) as u8;
            }
        });
    }
    info.nat = (w as u32, h as u32);
    info.full = true;
    info.facts = vec![(tr("Renk modu", "Color mode").into(), format!("{}, {} bit", ["RGB", tr("Gri", "Grayscale"), tr("Dizinli", "Indexed")].get(base as usize).unwrap_or(&""), depth.n * 8)), (tr("Katman sayısı", "Layer count").into(), count.to_string())];
    let opaque = out.chunks_exact(4).all(|c| c[3] == 255);
    Ok(Pix { w: w as u32, h: h as u32, data: out, opaque })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 1×1 kırmızı katmanlı sürüm 1 dosyası; katman konumu `n` kez yinelenir, adı `name` bayttır.
    fn file(n: usize, name: usize) -> Vec<u8> {
        let be = |v: &[u32]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        let mut b = [&b"gimp xcf file\0"[..], &be(&[1, 1, 0, 17, 1]), &[0], &be(&[0, 0])].concat();
        let at = b.len() + 4 * (n + 1);
        b.extend(be(&vec![at as u32; n]));
        b.extend(be(&[0]));
        b.extend(be(&[1, 1, 0, name as u32]));
        b.resize(b.len() + name, b'a');
        b.extend(be(&[0, 0]));
        let h = b.len() + 8;
        b.extend(be(&[h as u32, 0]));
        b.extend(be(&[1, 1, 3, h as u32 + 16]));
        b.extend(be(&[1, 1, h as u32 + 28]));
        b.extend([255, 0, 0]);
        b
    }
    #[test]
    fn repeated_layers_cannot_fill_memory() {
        let p = decode(&file(1, 5), &mut Info::default()).unwrap();
        assert_eq!(p.data, [0, 0, 255, 255]);
        // 1,2 MB'lık dosya, 1 MB'lık adı 50 000 kez gösterir: eski kod 50 GB isterdi
        let t = std::time::Instant::now();
        assert_eq!(decode(&file(50_000, 1 << 20), &mut Info::default()).err().unwrap(), BAD);
        assert!(t.elapsed().as_millis() < 500);
        // Katman sayısı sınırının altında da yineleme kabul edilmez
        assert_eq!(decode(&file(2, 5), &mut Info::default()).err().unwrap(), BAD);
    }
    /// Birbirinden farklı ama sayısı aşırı konumlar da durdurulur.
    #[test]
    fn layer_count_is_limited() {
        let mut b = [&b"gimp xcf file\0"[..], &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]].concat();
        (1..=LAYERS as u32 + 1).for_each(|i| b.extend((i * 4).to_be_bytes()));
        b.extend([0; 4]);
        let mut r = Rd { b: &b, at: 34, long: false };
        assert_eq!(r.ptrs().unwrap_err(), BAD);
    }
}
