//! Geliştirme araçları (yalnızca `--features arac` ile derlenir).
use crate::guvenli::Out;
use crate::{audio, decode, mpv, util};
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
            println!("{:?} {:?}", mpv::convert(&p(2), &Out::at(&p(3)), k, r, n(5) as u32, n(6) as u32, |_| {}), t.elapsed());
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
        // etiket dosya…: yaz, geri oku, sesin değişmediğini doğrula, eski hâline getir
        Some("etiket") => {
            for f in &a[2..] {
                let q = Path::new(f);
                let raw = |n: &str| {
                    let t = std::env::temp_dir().join(n);
                    mpv::pcm(q, &t, 48000).unwrap();
                    crate::loader::hash(&std::fs::read(t).unwrap())
                };
                let s = match audio::read(q) {
                    Ok(s) => s,
                    Err(e) => {
                        println!("{:<14} {e}", util::file_name(q));
                        continue;
                    }
                };
                let h0 = raw("better-a.raw");
                let mut v = s.v.clone();
                for (i, x) in ["Gülpembe", "Barış Manço", "Sözüm Meclisten Dışarı", "Barış Manço", "1981", "Anadolu Rock", "3/11", "1/1", "Barış Manço", "deneme"].iter().enumerate() {
                    v[i] = x.to_string();
                }
                let cover = std::fs::read(p(2).with_file_name("kapak.jpg")).unwrap();
                let r = audio::edit(q, &audio::Edit { v: Some(v.clone()), cover: Some(cover.clone()), lyrics: Some("[00:01.00]ilk satır\n[00:05.00]ikinci".into()), gain: Some((-2.0, 0.8)) });
                let n = audio::read(q).unwrap();
                println!("{:<14} {:?} alan={} kapak={} söz={} ses aynı={} {:?}", util::file_name(q), r, n.v == v, audio::cover(q) == Some(cover), n.lyrics.len(), raw("better-b.raw") == h0, n.facts);
            }
        }
        // ses kaynak hedef tür kbps [baş son geçiş]
        Some("ses") => {
            use mpv::Aud::*;
            let k = [Mp3, M4a, Opus, Ogg, Flac, Alac, Wav][a[4].parse::<usize>().unwrap()];
            let n = |i: usize| a[i].parse::<f64>().unwrap();
            let fx = if a.len() > 8 { mpv::AudFx { range: Some((n(6), n(7))), fade: n(8), ..Default::default() } } else { mpv::AudFx { level: true, ..Default::default() } };
            let t = Instant::now();
            println!("{:?} {:?} {:?}", mpv::convert_audio(&p(2), &Out::at(&p(3)), k, n(5) as u32, fx, 30.0, &|_| {}), t.elapsed(), audio::read(&p(3)).map(|s| (s.dur, s.v[0].clone(), s.cover, s.lyrics.len())));
            println!("  düzey {:?}", mpv::loudness(&p(3), &|_| {}));
        }
        // guncel dosya: gerçek sunucudaki son sürüm, eldeki kurulum dosyasıyla karşılaştırılır
        Some("guncel") => println!("{:?}", crate::guncel::probe(&p(2))),
        // suzgec dosya: her ses ayarı tek başına ve hepsi birlikte; çıkış düzeyi
        Some("suzgec") => {
            let sets: [(&str, &[(&str, &str)], bool); 8] = [
                ("düz", &[], false), ("bas", &[("eq", "1"), ("eq0", "7"), ("eq1", "6")], false), ("tiz kıs", &[("eq", "1"), ("eq5", "-12"), ("eq6", "-12"), ("eq7", "-12")], false),
                ("çapraz", &[("capraz", "1")], false), ("mono", &[("mono", "1")], false), ("denge sol", &[("denge", "-1")], false), ("karaoke", &[], true),
                ("hepsi", &[("eq", "1"), ("eq0", "7"), ("capraz", "1"), ("mono", "1"), ("denge", "0.5"), ("ses_esitle", "1")], true),
            ];
            for (n, kv, k) in sets {
                let mut s = util::Settings::load();
                kv.iter().for_each(|(a, b)| s.set(a, b));
                let f = crate::muzik::filters(&s, k);
                let o = std::env::temp_dir().join("better-suzgec.wav");
                let r = mpv::render_with(&p(2), &o, &f);
                let v: Vec<i16> = std::fs::read(&o).unwrap_or_default().chunks_exact(2).skip(39).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                let rms = |c: usize| (v.iter().skip(c).step_by(2).map(|x| (*x as f64).powi(2)).sum::<f64>() / (v.len().max(2) / 2) as f64).sqrt();
                println!("{n:<10} {r:?} sol {:.0} sağ {:.0}  {f}", rms(0), rms(1));
            }
        }
        // kes kaynak hedef baş son
        Some("kes") => println!("{:?}", mpv::cut_audio(&p(2), &Out::at(&p(3)), (a[4].parse().unwrap(), a[5].parse().unwrap()), |_| {}).map(|_| audio::copy_tags(&p(2), &p(3), None))),
        // yaz dosya şarkı sanatçı albüm no [kapak] [sözler]
        Some("yaz") => {
            let mut v: [String; 10] = Default::default();
            (v[0], v[1], v[2], v[6]) = (a[3].clone(), a[4].clone(), a[5].clone(), a[6].clone());
            let cover = a.get(7).filter(|s| !s.is_empty()).map(|f| audio::fit_cover(&std::fs::read(f).unwrap()).unwrap());
            println!("{:?}", audio::edit(&p(2), &audio::Edit { v: Some(v), cover, lyrics: a.get(8).map(|f| std::fs::read_to_string(f).unwrap()), gain: None }));
        }
        // dalga dosya
        Some("dalga") => {
            let t = Instant::now();
            let w = audio::wave(&p(2), 30.0).unwrap();
            println!("{:?} {:?}\n{:.2?}", t.elapsed(), &w.peaks[..12], w.bands(4.0));
        }
        // pngolc dosya: `image` ile Windows'un çözücüsü yan yana
        Some("pngolc") => {
            for _ in 0..4 {
                let b = std::fs::read(p(2)).unwrap();
                let t = Instant::now();
                let im = image::load_from_memory(&b).unwrap();
                let a = t.elapsed();
                let c = im.color();
                let t = Instant::now();
                decode::decode(&decode::Req::full(&p(2))).unwrap();
                println!("image {a:?} {c:?}  decode() {:?}", t.elapsed());
            }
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
