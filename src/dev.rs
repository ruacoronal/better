//! Geliştirme araçları (yalnızca `--features arac` ile derlenir).
use crate::{decode, mpv, util};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn run() -> bool {
    let a: Vec<String> = std::env::args().collect();
    let p = |i: usize| PathBuf::from(&a[i]);
    match a.get(1).map(|s| s.as_str()) {
        // coz dosya…
        Some("coz") => {
            for f in &a[2..] {
                let path = Path::new(f);
                for max in [Some((1920, 1080)), None] {
                    let t = Instant::now();
                    let r = decode::decode(&decode::Req { max, ..decode::Req::full(path) });
                    let s = match r {
                        Ok(o) => format!("{}x{} özgün {:?} tam={} sayfa={}", o.pix.w, o.pix.h, o.info.nat, o.info.full, o.info.pages),
                        Err(e) => format!("HATA {e}"),
                    };
                    println!("{:>9.1?} {} {s}", t.elapsed(), util::file_name(path));
                }
            }
        }
        // cevir kaynak hedef tür yükseklik kbps [başlangıç bitiş]
        Some("cevir") => {
            let k = match a[4].as_str() {
                "mp4" => mpv::Conv::Mp4,
                "gif" => mpv::Conv::Gif,
                "mp3" => mpv::Conv::Mp3,
                _ => mpv::Conv::Lossless,
            };
            let n = |i: usize| a[i].parse::<f64>().unwrap();
            let r = (a.len() > 8).then(|| (n(7), n(8)));
            let t = Instant::now();
            println!("{:?} {:?}", mpv::convert(&p(2), &p(3), k, r, n(5) as u32, n(6) as u32, |_| {}), t.elapsed());
        }
        // izler adres: mpv'nin gördüğü parça listesi
        Some("izler") => {
            let m = mpv::Mpv::new(&[("vo", "null"), ("ao", "null"), ("hls-bitrate", "max")]).unwrap();
            m.cmd(&["loadfile", &a[2]]).unwrap();
            println!("{:?}", m.wait_for(mpv::EV_PLAYBACK_RESTART, 15.0));
            println!("{:#?}", m.get("track-list"));
        }
        // kareler dosya
        Some("kareler") => {
            let (mut n, mut ms) = (0, 0);
            let r = decode::frames(&p(2), |_, d| {
                n += 1;
                ms += d;
                true
            });
            println!("{r:?} {n} kare, {ms} ms");
        }
        // simge kaynak.svg hedef.ico
        Some("simge") => {
            let o = decode::decode(&decode::Req { svg_px: 512, ..decode::Req::full(&p(2)) }).unwrap();
            std::fs::write(p(3), crate::export::ico(&o.pix).unwrap()).unwrap();
        }
        _ => return false,
    }
    true
}
