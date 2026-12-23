//! M3U/M3U8, PLS ve XSPF oynatma listeleri; yerel dosya veya ağ adresi.
use crate::dil::tr;
use crate::items::{is_url, Item};
use std::path::{Path, PathBuf};

pub struct Playlist {
    pub name: String,
    pub source: String,
    pub items: Vec<Item>,
}

pub fn decode_text(b: &[u8]) -> String {
    if b.starts_with(&[0xFF, 0xFE]) {
        return String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    }
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        // Eski listeler çoğunlukla Windows-1254 (Türkçe) ile yazılmıştır.
        Err(_) => b
            .iter()
            .map(|&c| match c {
                0xD0 => 'Ğ',
                0xDD => 'İ',
                0xDE => 'Ş',
                0xF0 => 'ğ',
                0xFD => 'ı',
                0xFE => 'ş',
                0x80 => '€',
                0x91 | 0x92 => '\'',
                0x93 | 0x94 => '"',
                0x96 | 0x97 => '-',
                c => c as char,
            })
            .collect(),
    }
}
fn attr(s: &str, k: &str) -> Option<String> {
    let low = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(p) = low[from..].find(k) {
        let at = from + p;
        let after = &s[at + k.len()..];
        let ok = at == 0 || !low.as_bytes()[at - 1].is_ascii_alphanumeric() && low.as_bytes()[at - 1] != b'-';
        if ok && after.starts_with("=\"") {
            return after[2..].split('"').next().map(|v| v.trim().to_string());
        }
        from = at + k.len();
    }
    None
}
fn unescape_url(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}
fn unescape_xml(s: &str) -> String {
    let mut o = s.trim().to_string();
    if let Some(c) = o.strip_prefix("<![CDATA[").and_then(|c| c.strip_suffix("]]>")) {
        return c.to_string();
    }
    for (a, b) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")] {
        o = o.replace(a, b);
    }
    o
}
/// Listedeki satırı, listenin bulunduğu yere göre tam yola ya da adrese çevirir.
fn resolve(loc: &str, base: &str) -> Option<Item> {
    let loc = loc.trim();
    if loc.is_empty() {
        return None;
    }
    // Kodi biçimi: adres|User-Agent=…&Referer=…
    if is_url(loc) {
        let (u, extra) = loc.split_once('|').unwrap_or((loc, ""));
        let mut it = Item::from_url(u);
        for kv in extra.split('&') {
            if let Some((k, v)) = kv.split_once('=') {
                header(&mut it, k, &unescape_url(v));
            }
        }
        return Some(it);
    }
    if is_url(base) {
        let (scheme, rest) = base.split_once("://")?;
        let host = rest.split('/').next()?;
        let u = if loc.starts_with('/') {
            format!("{scheme}://{host}{loc}")
        } else {
            let b = base.split('?').next()?;
            let dir = if b.len() > scheme.len() + 3 + host.len() { &b[..b.rfind('/')? + 1] } else { &format!("{b}/") };
            format!("{dir}{loc}")
        };
        return Some(Item::from_url(&u));
    }
    let local = if let Some(f) = loc.strip_prefix("file:///") { unescape_url(f).replace('/', "\\") } else { loc.replace('/', "\\") };
    let p = PathBuf::from(&local);
    let full = if p.is_absolute() || local.starts_with('\\') { p } else { Path::new(base).parent()?.join(p) };
    Some(Item::file(&full))
}
fn header(it: &mut Item, k: &str, v: &str) {
    let name = match k.trim().to_ascii_lowercase().as_str() {
        "user-agent" | "http-user-agent" => "user-agent",
        "referer" | "referrer" | "http-referrer" | "http-referer" => "referrer",
        _ => return,
    };
    it.opts.retain(|o| o.0 != name);
    it.opts.push((name.into(), v.trim().into()));
}

/// Bir M3U8 dosyası HLS yayınının kendisiyse (liste değilse) true.
pub fn is_hls(text: &str) -> bool {
    text.contains("#EXT-X-TARGETDURATION") || text.contains("#EXT-X-STREAM-INF") || text.contains("#EXT-X-MEDIA-SEQUENCE")
}

/// Yayının sunduğu bir kalite seçeneği.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub rate: i64,
    pub w: i64,
    pub h: i64,
    pub fps: i64,
}
/// HLS ana listesindeki kalite seçenekleri, yüksekten düşüğe.
pub fn variants(text: &str) -> Vec<Variant> {
    let mut v: Vec<Variant> = vec![];
    for l in text.lines().filter_map(|l| l.trim().strip_prefix("#EXT-X-STREAM-INF:")) {
        // Tırnak içindeki virgüller (CODECS="a,b") alan ayırıcı değildir.
        let mut quoted = false;
        let at = |k: &str| l.split(|c: char| {
            quoted ^= c == '"';
            c == ',' && !quoted
        }).find_map(|f| f.trim().strip_prefix(k)?.strip_prefix('=').map(str::to_string));
        let mut at = at;
        let rate = at("BANDWIDTH").and_then(|x| x.parse().ok()).unwrap_or(0);
        let (w, h) = at("RESOLUTION").and_then(|x| x.split_once('x').map(|(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(0)))).unwrap_or((0, 0));
        let fps = at("FRAME-RATE").and_then(|x| x.parse::<f64>().ok()).map_or(0, |f| f.round() as i64);
        if rate > 0 && !v.iter().any(|q| q.rate == rate) {
            v.push(Variant { rate, w, h, fps });
        }
    }
    v.sort_by_key(|q| std::cmp::Reverse((q.h, q.rate)));
    v
}

pub fn parse(bytes: &[u8], source: &str) -> Result<Playlist, String> {
    let t = decode_text(bytes);
    let head = t.trim_start();
    let mut items = vec![];
    let mut name = String::new();
    if is_hls(&t) {
        items.push(if is_url(source) { Item::from_url(source) } else { Item { kind: crate::formats::Kind::Video, ..Item::file(Path::new(source)) } });
    } else if head.starts_with('<') {
        for tr in t.split("<track").skip(1).filter(|s| s.starts_with(['>', ' ']) && s.contains("</track>")) {
            let tr = tr.split("</track>").next().unwrap_or("");
            let tag = |n: &str| tr.split_once(&format!("<{n}>")).and_then(|(_, r)| r.split_once(&format!("</{n}>"))).map(|(v, _)| unescape_xml(v));
            if let Some(mut it) = tag("location").and_then(|l| resolve(&l, source)) {
                if let Some(x) = tag("title").filter(|x| !x.is_empty()) {
                    it.title = x;
                }
                it.logo = tag("image").unwrap_or_default();
                it.group = tag("album").unwrap_or_default();
                items.push(it);
            }
        }
        let before = t.split("<trackList>").next().unwrap_or("");
        if let Some(x) = before.split_once("<title>").and_then(|(_, r)| r.split_once("</title>")) {
            name = unescape_xml(x.0);
        }
    } else if head.to_ascii_lowercase().starts_with("[playlist]") {
        let mut m = std::collections::BTreeMap::<u32, (String, String)>::new();
        for l in t.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let k = k.trim().to_ascii_lowercase();
            if let Some(n) = k.strip_prefix("file").and_then(|n| n.parse().ok()) {
                m.entry(n).or_default().0 = v.trim().into();
            } else if let Some(n) = k.strip_prefix("title").and_then(|n| n.parse().ok()) {
                m.entry(n).or_default().1 = v.trim().into();
            }
        }
        for (_, (f, ti)) in m {
            if let Some(mut it) = resolve(&f, source) {
                if !ti.is_empty() {
                    it.title = ti;
                }
                items.push(it);
            }
        }
    } else {
        let (mut title, mut logo, mut group) = (String::new(), String::new(), String::new());
        let mut heads: Vec<(String, String)> = vec![];
        for l in t.lines() {
            let l = l.trim();
            if let Some(x) = l.strip_prefix("#EXTINF:") {
                // Başlık, tırnak dışındaki ilk virgülden sonra gelir.
                let mut q = false;
                let at = x.char_indices().find(|(_, c)| {
                    if *c == '"' {
                        q = !q;
                    }
                    *c == ',' && !q
                });
                title = at.map(|(i, _)| x[i + 1..].trim().to_string()).unwrap_or_default();
                logo = attr(x, "tvg-logo").unwrap_or_default();
                if let Some(g) = attr(x, "group-title") {
                    group = g;
                }
                if title.is_empty() {
                    title = attr(x, "tvg-name").unwrap_or_default();
                }
            } else if let Some(x) = l.strip_prefix("#EXTGRP:") {
                group = x.trim().into();
            } else if let Some(x) = l.strip_prefix("#PLAYLIST:") {
                name = x.trim().into();
            } else if let Some((k, v)) = l.strip_prefix("#EXTVLCOPT:").and_then(|x| x.split_once('=')) {
                heads.push((k.into(), v.into()));
            } else if l.starts_with('#') || l.is_empty() {
                continue;
            } else if let Some(mut it) = resolve(l, source) {
                if !title.is_empty() {
                    it.title = std::mem::take(&mut title);
                }
                it.logo = std::mem::take(&mut logo);
                it.group = std::mem::take(&mut group);
                for (k, v) in heads.drain(..) {
                    header(&mut it, &k, &v);
                }
                items.push(it);
            }
        }
    }
    if items.is_empty() {
        return Err(tr("Bu listede oynatılabilir öğe bulunamadı", "No playable items were found in this list").into());
    }
    if name.is_empty() {
        name = if is_url(source) { Item::from_url(source).title } else { Path::new(source).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() };
    }
    Ok(Playlist { name, source: source.into(), items })
}
pub fn open(source: &str) -> Result<Playlist, String> {
    let b = if is_url(source) { crate::net::get(source, 64 << 20)? } else { crate::decode::read_file(Path::new(source))? };
    parse(&b, source)
}
/// UTF-8 M3U8 olarak yazar.
pub fn write(path: &Path, items: &[Item]) -> std::io::Result<()> {
    let mut s = String::from("#EXTM3U\r\n");
    for i in items {
        let clean = |v: &str| v.replace(['\r', '\n', '"'], " ");
        s += "#EXTINF:-1";
        if !i.logo.is_empty() {
            s += &format!(" tvg-logo=\"{}\"", clean(&i.logo));
        }
        if !i.group.is_empty() {
            s += &format!(" group-title=\"{}\"", clean(&i.group));
        }
        s += &format!(",{}\r\n", clean(&i.title));
        for (k, v) in &i.opts {
            s += &format!("#EXTVLCOPT:http-{k}={}\r\n", clean(v));
        }
        s += &format!("{}\r\n", i.path.to_string_lossy());
    }
    crate::util::write_atomic(path, s.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kalite_secenekleri() {
        let t = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1.4d,mp4a.40\",RESOLUTION=640x360\na.m3u8\n#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=1,BANDWIDTH=5000000,RESOLUTION=1920x1080,FRAME-RATE=59.940\nb.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5000000\nyedek.m3u8\n";
        assert_eq!(variants(t), vec![Variant { rate: 5000000, w: 1920, h: 1080, fps: 60 }, Variant { rate: 800000, w: 640, h: 360, fps: 0 }]);
    }
    #[test]
    fn iptv() {
        let t = "#EXTM3U\n#EXTINF:-1 tvg-id=\"a\" tvg-logo=\"http://x/l.png\" group-title=\"Haber, Spor\",Kanal 1, HD\n#EXTVLCOPT:http-user-agent=UA 1\nhttp://a.b/c.m3u8\n#EXTINF:-1,İkinci\nhttp://a.b/2|User-Agent=X%20Y&Referer=http://r/\n";
        let p = parse(t.as_bytes(), "C:\\l\\liste.m3u").unwrap();
        assert_eq!(p.items.len(), 2);
        assert_eq!((p.items[0].title.as_str(), p.items[0].group.as_str(), p.items[0].logo.as_str()), ("Kanal 1, HD", "Haber, Spor", "http://x/l.png"));
        assert_eq!(p.items[0].opts, vec![("user-agent".to_string(), "UA 1".to_string())]);
        assert_eq!(p.items[1].opts[0].1, "X Y");
        assert_eq!(p.items[1].group, "");
        assert_eq!(p.name, "liste");
    }
    #[test]
    fn relative_and_pls() {
        let p = parse(b"alt/film.mkv\r\n..\\b.mp3", "C:\\m\\l.m3u").unwrap();
        assert_eq!(p.items[0].path, PathBuf::from("C:\\m\\alt\\film.mkv"));
        let p = parse(b"seg/1.ts", "http://h/x/l.m3u?a=1").unwrap();
        assert_eq!(p.items[0].key(), "http://h/x/seg/1.ts");
        let p = parse(b"/k.ts", "http://h/x/l.m3u").unwrap();
        assert_eq!(p.items[0].key(), "http://h/k.ts");
        let p = parse(b"[playlist]\nFile2=http://b/\nTitle2=B\nFile1=http://a/\nTitle1=A\n", "x.pls").unwrap();
        assert_eq!(p.items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    }
    #[test]
    fn xspf_hls_1254() {
        let x = "<?xml version=\"1.0\"?><playlist><title>L &amp; M</title><trackList><track><location>file:///C:/a%20b.mp4</location><title>Bir</title></track><track><location>http://h/2</location></track></trackList></playlist>";
        let p = parse(x.as_bytes(), "a.xspf").unwrap();
        assert_eq!((p.items.len(), p.name.as_str()), (2, "L & M"));
        assert_eq!(p.items[0].path, PathBuf::from("C:\\a b.mp4"));
        let p = parse(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8", "http://h/m.m3u8").unwrap();
        assert_eq!((p.items.len(), p.items[0].key().as_str()), (1, "http://h/m.m3u8"));
        assert!(parse(b"#EXTM3U\n#EXTINF:-1,\xDEark\xFD\nhttp://h/1", "a.m3u").unwrap().items[0].title == "Şarkı");
        assert!(parse(b"#EXTM3U\n", "a.m3u").is_err());
    }
    #[test]
    fn roundtrip() {
        let f = std::env::temp_dir().join("better-test.m3u8");
        let mut it = Item::from_url("http://h/1.ts");
        (it.title, it.group) = ("Çay".into(), "Grup".into());
        it.opts.push(("user-agent".into(), "U".into()));
        write(&f, &[it]).unwrap();
        let p = open(&f.to_string_lossy()).unwrap();
        assert_eq!((p.items[0].title.as_str(), p.items[0].group.as_str(), p.items[0].opts.len()), ("Çay", "Grup", 1));
        let _ = std::fs::remove_file(f);
    }
}
