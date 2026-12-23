//! Biçim sınamaları: depodaki küçük örnekler ve burada üretilen dosyalar açılmalı; kesik ya da
//! bozulmuş hâlleri programı düşürmeden, kısa sürede hata vermeli.
use crate::decode::{decode, Req};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("better-{n}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn samples() -> Vec<(String, Vec<u8>)> {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("testler/ornek");
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(d).unwrap().flatten().map(|f| (f.file_name().into_string().unwrap(), std::fs::read(f.path()).unwrap())).collect();
    let px = image::RgbImage::from_fn(64, 40, |x, y| image::Rgb([(x * 4) as u8, (y * 6) as u8, 128]));
    let px = image::DynamicImage::ImageRgb8(px);
    for (e, f) in [("jpg", image::ImageFormat::Jpeg), ("png", image::ImageFormat::Png), ("bmp", image::ImageFormat::Bmp), ("tif", image::ImageFormat::Tiff), ("tga", image::ImageFormat::Tga), ("qoi", image::ImageFormat::Qoi), ("ppm", image::ImageFormat::Pnm), ("ico", image::ImageFormat::Ico), ("gif", image::ImageFormat::Gif), ("hdr", image::ImageFormat::Hdr), ("exr", image::ImageFormat::OpenExr)] {
        let mut b = std::io::Cursor::new(vec![]);
        let p = match e {
            "hdr" | "exr" => image::DynamicImage::ImageRgb32F(px.to_rgb32f()),
            "ico" => image::DynamicImage::ImageRgba8(px.to_rgba8()),
            _ => px.clone(),
        };
        p.write_to(&mut b, f).unwrap();
        v.push((format!("uretilen.{e}"), b.into_inner()));
    }
    v
}
/// Bozuk olması beklenenler.
const BAD: [&str; 2] = ["bozuk.jpg", "parola.pdf"];

#[test]
fn every_sample_opens() {
    let d = dir("ornek");
    for (n, b) in samples() {
        let p = d.join(&n);
        std::fs::write(&p, &b).unwrap();
        let o = decode(&Req::open(&p));
        if BAD.contains(&n.as_str()) {
            assert!(o.is_err(), "{n} açılmamalıydı");
        } else {
            let o = o.unwrap_or_else(|e| panic!("{n}: {e}"));
            assert!(o.pix.w > 0 && o.pix.data.len() == (o.pix.w * o.pix.h * 4) as usize, "{n}");
            if n.starts_with("uretilen") {
                assert_eq!((o.pix.w, o.pix.h), (64, 40), "{n}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(d);
}
#[test]
fn damaged_samples_fail_quietly() {
    let d = dir("kesik");
    let mut worst = (Duration::ZERO, String::new());
    for (n, b) in samples() {
        let mut v: Vec<(String, Vec<u8>)> = [0, 1, 8, b.len() / 4, b.len() / 2, b.len() * 9 / 10, b.len().saturating_sub(1)].iter().map(|&c| (format!("{c}-{n}"), b[..c.min(b.len())].to_vec())).collect();
        // Her koşuda aynı baytlar bozulur.
        let mut s = 0x9e37_79b9u32;
        for k in 0..6 {
            let mut c = b.clone();
            for _ in 0..1 + k * 4 {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = s as usize % c.len().max(1);
                c[i] ^= (s >> 24) as u8 | 1;
            }
            v.push((format!("x{k}-{n}"), c));
        }
        for (m, c) in v {
            let p = d.join(&m);
            std::fs::write(&p, c).unwrap();
            let t = Instant::now();
            // Sonuç başarı ya da hata olabilir; önemli olan düşmemesi.
            let r = std::panic::catch_unwind(|| decode(&Req::open(&p)).map(|o| o.pix.w));
            if t.elapsed() > worst.0 {
                worst = (t.elapsed(), m.clone());
            }
            assert!(r.is_ok(), "{m} çözücüyü düşürdü");
            let _ = std::fs::remove_file(p);
        }
    }
    println!("en yavaş: {} {:?}", worst.1, worst.0);
    assert!(worst.0 < Duration::from_secs(20), "{} {:?}", worst.1, worst.0);
    let _ = std::fs::remove_dir_all(d);
}
