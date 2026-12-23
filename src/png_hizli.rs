//! PNG için kısa yol: satırlar açıldıkça öbür çekirdekte ekran boyuna küçültülür.
//! Windows'un çözücüsü görüntünün tamamını önce belleğe açar; büyük PNG'lerde bekleme oradan gelir.
//! sRGB dışında renk profilli, iç içe geçmeli (interlaced) ya da bozuk dosyalar `None` ile Windows'un çözücüsüne bırakılır.
use crate::trf;
use crate::decode::{fit, Pix, Res};
use crate::sinir::{self, area, check, zeroed};
use std::io::Cursor;
use std::sync::mpsc::{channel, sync_channel};

/// Alanla orantılı küçültme: her kaynak satırı geldiğinde hedefe ağırlığı kadar eklenir.
struct Down {
    w: usize,
    h: usize,
    tw: usize,
    th: usize,
    /// O an dolan hedef satır ve bir sonraki.
    acc: [Vec<f32>; 2],
    row: usize,
    y: usize,
    line: Vec<f32>,
}
impl Down {
    fn new((w, h): (u32, u32), (tw, th): (u32, u32)) -> Down {
        let n = tw as usize * 4;
        Down { w: w as usize, h: h as usize, tw: tw as usize, th: th as usize, acc: [vec![0.0; n], vec![0.0; n]], row: 0, y: 0, line: vec![0.0; n] }
    }
    fn push<const N: usize>(&mut self, src: &[u8], out: &mut [u8]) {
        let s = self.tw as f32 / self.w as f32;
        // BGRA sırasında, saydamlıkla çarpılmış
        let px = |x: usize| -> [f32; 4] {
            let p = &src[x * N..x * N + N];
            match N {
                1 => [p[0] as f32, p[0] as f32, p[0] as f32, 255.0],
                2 => {
                    let v = p[0] as f32 * p[1] as f32 / 255.0;
                    [v, v, v, p[1] as f32]
                }
                3 => [p[2] as f32, p[1] as f32, p[0] as f32, 255.0],
                _ => {
                    let a = p[3] as f32 / 255.0;
                    [p[2] as f32 * a, p[1] as f32 * a, p[0] as f32 * a, p[3] as f32]
                }
            }
        };
        let step = self.w as f64 / self.tw as f64;
        for (i, d) in self.line.chunks_exact_mut(4).enumerate() {
            let (a, b) = (i as f64 * step, (i + 1) as f64 * step);
            let (x0, x1) = (a as usize, (b as usize).min(self.w));
            let mut t = px(x0).map(|v| v * (1.0 - a.fract() as f32));
            if N == 3 {
                // En sık durum: tamsayı toplamı derleyici tarafından topluca işlenir.
                let mut n = [0u32; 3];
                for p in src[(x0 + 1) * 3..x1 * 3].chunks_exact(3) {
                    n[0] += p[2] as u32;
                    n[1] += p[1] as u32;
                    n[2] += p[0] as u32;
                }
                t = [t[0] + n[0] as f32, t[1] + n[1] as f32, t[2] + n[2] as f32, t[3] + 255.0 * (x1 - x0 - 1) as f32];
            } else {
                for x in x0 + 1..x1 {
                    let p = px(x);
                    (0..4).for_each(|k| t[k] += p[k]);
                }
            }
            if x1 < self.w && b.fract() > 1e-6 {
                let (p, f) = (px(x1), b.fract() as f32);
                (0..4).for_each(|k| t[k] += p[k] * f);
            }
            (0..4).for_each(|k| d[k] = t[k] * s);
        }
        let v = self.th as f64 / self.h as f64;
        let (a, b) = (self.y as f64 * v, (self.y + 1) as f64 * v);
        self.y += 1;
        let edge = (self.row + 1) as f64;
        let w0 = (b.min(edge) - a) as f32;
        self.acc[0].iter_mut().zip(&self.line).for_each(|(d, l)| *d += l * w0);
        if b >= edge - 1e-6 || self.y == self.h {
            if b > edge {
                let w1 = (b - edge) as f32;
                self.acc[1].iter_mut().zip(&self.line).for_each(|(d, l)| *d += l * w1);
            }
            if let Some(o) = out.chunks_exact_mut(self.tw * 4).nth(self.row) {
                o.iter_mut().zip(&self.acc[0]).for_each(|(o, v)| *o = (v + 0.5) as u8);
            }
            self.acc.swap(0, 1);
            self.acc[1].fill(0.0);
            self.row += 1;
        }
    }
}
fn copy<const N: usize>(src: &[u8], out: &mut [u8]) {
    for (p, d) in src.chunks_exact(N).zip(out.chunks_exact_mut(4)) {
        let m = |v: u8, a: u8| ((v as u32 * a as u32 + 127) / 255) as u8;
        let c: [u8; 4] = match N {
            1 => [p[0], p[0], p[0], 255],
            2 => [m(p[0], p[1]), m(p[0], p[1]), m(p[0], p[1]), p[1]],
            3 => [p[2], p[1], p[0], 255],
            _ => [m(p[2], p[3]), m(p[1], p[3]), m(p[0], p[3]), p[3]],
        };
        d.copy_from_slice(&c);
    }
}
/// (görüntü, özgün boyut, bilgi satırı). sRGB profilli ekran görüntüleri de buradan geçer.
pub fn decode(bytes: &[u8], max: Option<(u32, u32)>) -> Res<Option<(Pix, (u32, u32), String)>> {
    let mut o = png::DecodeOptions::default();
    o.set_ignore_checksums(true);
    o.set_ignore_text_chunk(true);
    let mut d = png::Decoder::new_with_options(Cursor::new(bytes), o);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let Ok(mut r) = d.read_info() else { return Ok(None) };
    let i = r.info();
    let odd_gamma = i.srgb.is_none() && i.source_gamma.is_some_and(|g| (g.into_value() - 0.45455).abs() > 0.002);
    if i.interlaced || i.icc_profile.as_ref().is_some_and(|p| crate::decode::foreign(p)) || i.animation_control.is_some() || odd_gamma || i.width == 0 || i.height == 0 {
        return Ok(None);
    }
    let nat = (i.width, i.height);
    let fact = if i.color_type == png::ColorType::Indexed { trf!("{} bit (paletli)", "{} bit (palette)", i.bit_depth as u8) } else { trf!("{} bit × {} kanal", "{} bit × {} channels", i.bit_depth as u8, i.color_type.samples()) };
    let to = max.map_or(nat, |m| fit(nat, m));
    // İki kattan az küçülecekse tamamı saklanır: yakınlaştırınca yeniden çözmek gerekmez.
    let down = to.0 as u64 * 2 <= nat.0 as u64 || to.0 as f32 <= nat.0 as f32 * 0.75 && area(nat.0, nat.1, 1) > 12_000_000;
    let (w, h) = if down { to } else { nat };
    if area(nat.0, nat.1, 1) > 150_000_000 {
        sinir::room(area(nat.0, nat.1, 1))?;
    }
    let mut data = zeroed(area(w, h, 4))?;
    let n = r.output_color_type().0.samples();
    let Some(line) = r.output_line_size(nat.0) else { return Ok(None) };
    let per = ((256 << 10) / line).clamp(1, 256);
    let whole = std::thread::scope(|s| -> Res<bool> {
        let (tx, rx) = sync_channel::<(usize, Vec<u8>)>(6);
        let (back, free) = channel::<Vec<u8>>();
        let out = &mut data;
        let work = s.spawn(move || {
            let mut dn = down.then(|| Down::new(nat, (w, h)));
            let mut y = 0;
            for (rows, b) in rx {
                for l in b[..rows * line].chunks_exact(line) {
                    if let Some(d) = &mut dn {
                        match n {
                            1 => d.push::<1>(l, out),
                            2 => d.push::<2>(l, out),
                            3 => d.push::<3>(l, out),
                            _ => d.push::<4>(l, out),
                        }
                    } else {
                        let o = &mut out[y * w as usize * 4..(y + 1) * w as usize * 4];
                        match n {
                            1 => copy::<1>(l, o),
                            2 => copy::<2>(l, o),
                            3 => copy::<3>(l, o),
                            _ => copy::<4>(l, o),
                        }
                    }
                    y += 1;
                }
                let _ = back.send(b);
            }
            y == nat.1 as usize
        });
        let mut left = nat.1 as usize;
        'all: while left > 0 {
            if let Err(e) = check() {
                drop(tx);
                let _ = work.join();
                return Err(e);
            }
            let mut b = free.try_recv().unwrap_or_else(|_| vec![0; line * per]);
            let k = per.min(left);
            for j in 0..k {
                if !matches!(r.read_row(&mut b[j * line..(j + 1) * line]), Ok(Some(_))) {
                    break 'all; // eksik dosya: açılabilen kısmını Windows'un çözücüsü gösterir
                }
            }
            left -= k;
            if tx.send((k, b)).is_err() {
                break;
            }
        }
        drop(tx);
        Ok(work.join().unwrap_or(false))
    })?;
    if !whole {
        return Ok(None);
    }
    let opaque = n % 2 == 1 || data.chunks_exact(4).all(|c| c[3] == 255);
    Ok(Some((Pix { w, h, data, opaque }, nat, fact)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(w: u32, h: u32, c: png::ColorType, f: impl Fn(u32, u32) -> Vec<u8>) -> Vec<u8> {
        let mut b = vec![];
        let mut e = png::Encoder::new(&mut b, w, h);
        e.set_color(c);
        let d: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y)).collect();
        e.write_header().unwrap().write_image_data(&d).unwrap();
        b
    }
    #[test]
    fn rows_become_pixels() {
        let b = make(3, 2, png::ColorType::Rgb, |x, y| vec![x as u8 * 10, y as u8 * 20, 7]);
        let (p, nat, _) = decode(&b, None).unwrap().unwrap();
        assert_eq!((p.w, p.h, nat, p.opaque), (3, 2, (3, 2), true));
        assert_eq!(&p.data[16..20], [7, 20, 10, 255]);
        let b = make(1, 1, png::ColorType::Rgba, |_, _| vec![200, 100, 50, 128]);
        let p = decode(&b, None).unwrap().unwrap().0;
        assert_eq!((&p.data[..], p.opaque), (&[25u8, 50, 100, 128][..], false));
        assert!(decode(&b[..b.len() / 2], None).unwrap().is_none());
    }
    /// Kesirli oranda da ortalama parlaklık korunmalı, düz renk düz kalmalı.
    #[test]
    fn shrinks_by_area() {
        for (w, h) in [(1000, 700), (997, 701), (4001, 13)] {
            let b = make(w, h, png::ColorType::Rgb, |_, _| vec![250, 130, 3]);
            let p = decode(&b, Some((331, 217))).unwrap().unwrap().0;
            assert_eq!((p.w, p.h), fit((w, h), (331, 217)));
            assert!(p.data.chunks_exact(4).all(|c| c == [3, 130, 250, 255]), "{w}x{h}");
        }
        let b = make(900, 900, png::ColorType::Grayscale, |x, _| vec![if x < 450 { 0 } else { 200 }]);
        let p = decode(&b, Some((300, 300))).unwrap().unwrap().0;
        assert_eq!((p.data[149 * 4], p.data[150 * 4]), (0, 200));
    }
}
