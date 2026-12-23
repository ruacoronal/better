//! Çekim bilgileri (EXIF) ve konum.
use crate::dil::tr;
use crate::trf;
use crate::util::fmt_num;
use exif::{Exif, In, Tag, Value};
use std::path::Path;

type Rows = Vec<(String, String)>;

fn text(e: &Exif, t: Tag) -> Option<String> {
    let f = e.get_field(t, In::PRIMARY)?;
    let s = match &f.value {
        Value::Ascii(v) => v.iter().map(|b| String::from_utf8_lossy(b).trim_matches(['\0', ' ']).to_string()).find(|s| !s.is_empty())?,
        _ => f.display_value().to_string(),
    };
    (!s.is_empty()).then_some(s)
}
fn num(e: &Exif, t: Tag) -> Option<f64> {
    match &e.get_field(t, In::PRIMARY)?.value {
        Value::Rational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        Value::SRational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        v => v.get_uint(0).map(|u| u as f64),
    }
}
fn coord(e: &Exif, t: Tag, r: Tag, neg: &str) -> Option<f64> {
    let Value::Rational(v) = &e.get_field(t, In::PRIMARY)?.value else { return None };
    if v.len() < 3 || v.iter().any(|x| x.denom == 0) {
        return None;
    }
    let d = v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0;
    Some(if text(e, r)?.to_uppercase().starts_with(neg) { -d } else { d })
}
pub fn read(p: &Path) -> (Rows, Option<(f64, f64)>) {
    let Some(e) = crate::decode::read_file(p).ok().and_then(|b| crate::decode::read_exif(&b)) else { return (vec![], None) };
    rows(&e)
}
fn rows(e: &Exif) -> (Rows, Option<(f64, f64)>) {
    let mut v: Rows = vec![];
    let mut add = |l: &str, s: Option<String>| {
        if let Some(s) = s.filter(|s| !s.trim().is_empty()) {
            v.push((l.into(), s));
        }
    };
    let (mk, md) = (text(e, Tag::Make).unwrap_or_default(), text(e, Tag::Model).unwrap_or_default());
    // "Canon" + "Canon EOS R5" yinelenmesin.
    let first = mk.split(' ').next().unwrap_or("").to_lowercase();
    add(tr("Makine", "Camera"), Some(if md.to_lowercase().starts_with(&first) { md } else { format!("{mk} {md}") }));
    add(tr("Objektif", "Lens"), text(e, Tag::LensModel));
    add(tr("Enstantane", "Shutter speed"), num(e, Tag::ExposureTime).filter(|t| *t > 0.0).map(|t| if t < 0.3 { trf!("1/{:.0} sn", "1/{:.0} s", 1.0 / t) } else { trf!("{} sn", "{} s", fmt_num(t, 1)) }));
    add(tr("Diyafram", "Aperture"), num(e, Tag::FNumber).filter(|f| *f > 0.0).map(|f| format!("f/{}", fmt_num(f, 1))));
    add("ISO", num(e, Tag::PhotographicSensitivity).map(|i| format!("{i:.0}")));
    add(tr("Odak uzaklığı", "Focal length"), num(e, Tag::FocalLength).filter(|f| *f > 0.0).map(|f| format!("{} mm", fmt_num(f, if f.fract() > 0.05 { 1 } else { 0 }))));
    add(tr("Pozlama telafisi", "Exposure compensation"), num(e, Tag::ExposureBiasValue).filter(|b| b.abs() > 0.01).map(|b| format!("{b:+.1} EV")).map(|s| if crate::dil::en() { s } else { s.replace('.', ",") }));
    add(tr("Flaş", "Flash"), num(e, Tag::Flash).map(|f| if f as u32 & 1 == 1 { tr("Patladı", "Fired").into() } else { tr("Patlamadı", "Did not fire").to_string() }));
    add(tr("Çekim zamanı", "Date taken"), text(e, Tag::DateTimeOriginal).map(|d| {
        // "2024:05:01 14:03:22" → "01.05.2024 14:03"
        let c: Vec<&str> = d.split([':', ' ']).collect();
        if c.len() >= 5 { format!("{}.{}.{} {}:{}", c[2], c[1], c[0], c[3], c[4]) } else { d.clone() }
    }));
    add(tr("Yazılım", "Software"), text(e, Tag::Software));
    add(tr("Fotoğrafçı", "Photographer"), text(e, Tag::Artist));
    let gps = coord(e, Tag::GPSLatitude, Tag::GPSLatitudeRef, "S").zip(coord(e, Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")).filter(|g| g.0.abs() <= 90.0 && g.1.abs() <= 180.0);
    add(tr("Konum", "Location"), gps.map(|g| format!("{:.5}, {:.5}", g.0, g.1)));
    (v, gps)
}
