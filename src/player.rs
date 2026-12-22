//! Oynatıcı durumu. mpv arka planda başlar; özellikler gözlenir, arayüz hiç beklemez.
use crate::items::Item;
use crate::loader::{post, Msg, Tx, WM_MPV};
use crate::mpv::*;
use crate::util::Settings;
use std::collections::HashMap;

pub enum Ev {
    Swap(i64),
    Loaded,
    Shown,
    Ended,
    Failed(String),
}
#[derive(Clone, Debug)]
pub struct Track {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub on: bool,
    pub second: bool,
    pub h: i64,
    pub rate: i64,
    pub cover: bool,
}
#[derive(Default)]
pub struct Player {
    pub mpv: Option<Mpv>,
    starting: bool,
    pub v: HashMap<String, Val>,
    pub key: String,
    pub title: String,
    pub ab: (Option<f64>, Option<f64>),
    pending: Option<(String, String)>,
    /// Yayının sunduğu kaliteler ve seçilen bit hızı (0: en yüksek).
    pub variants: Vec<crate::playlist::Variant>,
    pub rate: i64,
    pub sub_pos: i64,
    opts: String,
    pub loaded: bool,
    size: (u32, u32),
}
pub const FONTS: [&str; 6] = ["Segoe UI", "Arial", "Verdana", "Georgia", "Trebuchet MS", "Consolas"];
pub const COLORS: [u32; 6] = [0xffffff, 0xffe45c, 0x7fe3ff, 0x9bf08a, 0xffb3c7, 0xc9c9ce];
pub const PAGES: [(&str, &str); 5] = [("Otomatik", "auto"), ("UTF-8", "utf-8"), ("Türkçe (1254)", "cp1254"), ("Batı (1252)", "cp1252"), ("Kiril (1251)", "cp1251")];
/// Görüntü işleme kalitesi.
pub const RENDER: [&str; 3] = ["Hızlı", "Dengeli", "En iyi"];

unsafe extern "C" fn wake(_: *mut std::ffi::c_void) {
    post(WM_MPV);
}
fn q(v: &str) -> String {
    format!("%{}%{v}", v.len())
}

impl Player {
    pub fn start(&mut self, tx: &Tx, size: (u32, u32), st: &Settings) {
        if self.mpv.is_some() || self.starting {
            return;
        }
        self.starting = true;
        self.size = size;
        let sz = format!("{}x{}", size.0.max(16), size.1.max(16));
        let vol = format!("{}", st.num("ses", 100.0));
        let mut o: Vec<(String, String)> = [
            ("vo", "gpu-next"), ("gpu-api", "d3d11"), ("gpu-context", "d3d11"), ("d3d11-output-mode", "composition"), ("d3d11-composition-size", &sz),
            ("hwdec", "auto-safe"), ("keep-open", "yes"), ("idle", "yes"), ("force-window", "yes"), ("volume", &vol), ("volume-max", "150"),
            ("audio-client-name", "Better"), ("sub-auto", "fuzzy"), ("sub-file-paths", "sub:subs:subtitles:altyazi:altyazı:altyazılar"), ("slang", "tr,tur,en,eng"),
            ("osd-level", "0"), ("background", "color"), ("background-color", "#000000"), ("audio-display", "embedded-first"),
            ("image-display-duration", "inf"), ("cache", "auto"), ("demuxer-max-bytes", "256MiB"), ("hls-bitrate", "max"), ("video-sync", "audio"), ("network-timeout", "20"),
            ("input-vo-keyboard", "no"), ("input-cursor", "no"), ("screenshot-format", "png"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        o.extend(sub_opts(st));
        o.extend(render_opts(st));
        for (k, m) in [("v_parlaklik", "brightness"), ("v_kontrast", "contrast"), ("v_doygunluk", "saturation"), ("v_gama", "gamma")] {
            o.push((m.into(), format!("{:.0}", st.num(k, 0.0))));
        }
        let tx = tx.clone();
        std::thread::spawn(move || {
            let r: Vec<(&str, &str)> = o.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            tx.send(Msg::Player(Mpv::new(&r)));
        });
    }
    pub fn ready(&mut self, m: Mpv) {
        for (n, f) in [
            ("time-pos", F_DOUBLE), ("duration", F_DOUBLE), ("pause", F_FLAG), ("volume", F_DOUBLE), ("mute", F_FLAG), ("speed", F_DOUBLE), ("eof-reached", F_FLAG),
            ("track-list", F_NODE), ("dwidth", F_INT64), ("dheight", F_INT64), ("display-swapchain", F_INT64), ("video-bitrate", F_INT64), ("audio-bitrate", F_INT64),
            ("paused-for-cache", F_FLAG), ("cache-buffering-state", F_INT64), ("demuxer-cache-duration", F_DOUBLE), ("demuxer-cache-time", F_DOUBLE), ("cache-speed", F_INT64),
            ("media-title", F_STRING), ("metadata", F_NODE), ("chapter-list", F_NODE), ("chapter", F_INT64), ("sub-delay", F_DOUBLE), ("audio-delay", F_DOUBLE), ("hwdec-current", F_STRING),
            ("container-fps", F_DOUBLE), ("frame-drop-count", F_INT64), ("video-format", F_STRING), ("audio-codec-name", F_STRING), ("audio-params", F_NODE), ("video-params", F_NODE),
            ("loop-file", F_STRING), ("file-format", F_STRING), ("seekable", F_FLAG), ("video-rotate", F_INT64),
        ] {
            m.observe(1, n, f);
        }
        m.set_wakeup(wake, std::ptr::null_mut());
        self.mpv = Some(m);
        self.starting = false;
        self.resize(self.size.0, self.size.1);
        if let Some((u, o)) = self.pending.take() {
            self.load(&u, &o);
        }
        post(WM_MPV);
    }
    fn load(&self, url: &str, opts: &str) {
        if let Some(m) = &self.mpv {
            m.cmd_async(1, &["loadfile", url, "replace", "-1", opts]);
        }
    }
    pub fn open(&mut self, it: &Item, start: Option<f64>) {
        let mut o = vec!["pause=no".to_string()];
        if let Some(s) = start {
            o.push(format!("start={s:.2}"));
        }
        let extra: Vec<String> = it.opts.iter().map(|(k, v)| format!("{k}={}", q(v))).collect();
        o.extend(extra.iter().cloned());
        self.opts = extra.join(",");
        self.variants.clear();
        self.rate = 0;
        self.key = it.key();
        self.title = it.title.clone();
        self.ab = (None, None);
        self.loaded = false;
        for k in ["time-pos", "duration", "track-list", "video-bitrate", "audio-bitrate", "metadata", "chapter-list", "dwidth", "dheight", "video-format", "audio-codec-name"] {
            self.v.remove(k);
        }
        let o = o.join(",");
        if self.mpv.is_some() {
            self.set("ab-loop-a", "no");
            self.set("ab-loop-b", "no");
            self.set("video-rotate", "0");
            self.load(&self.key, &o);
        } else {
            self.pending = Some((self.key.clone(), o));
        }
    }
    /// Yayını seçilen kalitede, kaldığı yerden yeniden açar.
    pub fn set_rate(&mut self, rate: i64) {
        self.rate = rate;
        let mut o = vec![if rate > 0 { format!("hls-bitrate={rate}") } else { "hls-bitrate=max".into() }];
        // Canlı yayında konum anlamsızdır; yalnızca süresi belli olanlarda kaldığı yere dönülür.
        if self.num("duration") > 0.0 && self.flag("seekable") {
            o.push(format!("start={:.2}", self.num("time-pos")));
        }
        if !self.opts.is_empty() {
            o.push(self.opts.clone());
        }
        self.load(&self.key.clone(), &o.join(","));
    }
    pub fn is_hls(&self) -> bool {
        self.v.get("track-list").is_some_and(|l| l.list().iter().any(|t| t.get("hls-bitrate").int() > 0))
    }
    pub fn stop(&mut self) {
        self.pending = None;
        self.key.clear();
        self.loaded = false;
        self.cmd(&["stop"]);
    }
    pub fn cmd(&self, a: &[&str]) {
        if let Some(m) = &self.mpv {
            m.cmd_async(2, a);
        }
    }
    pub fn set(&self, k: &str, v: &str) {
        if let Some(m) = &self.mpv {
            m.set(k, v);
        }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        self.size = (w, h);
        self.set("d3d11-composition-size", &format!("{}x{}", w.max(16), h.max(16)));
    }
    pub fn pump(&mut self) -> Vec<Ev> {
        let mut out = vec![];
        let Some(m) = &self.mpv else { return out };
        loop {
            let e = m.wait(0.0);
            match e.id {
                EV_NONE => break,
                EV_LOG => log_event(e),
                EV_PROPERTY => {
                    let p = unsafe { &*(e.data as *const EventProperty) };
                    let n = unsafe { std::ffi::CStr::from_ptr(p.name) }.to_string_lossy().into_owned();
                    let v = unsafe { prop_val(p) };
                    if n == "display-swapchain" {
                        out.push(Ev::Swap(v.int()));
                    }
                    if n == "eof-reached" && v.flag() && self.loaded {
                        out.push(Ev::Ended);
                    }
                    self.v.insert(n, v);
                }
                EV_FILE_LOADED => {
                    self.loaded = true;
                    out.push(Ev::Loaded);
                }
                EV_PLAYBACK_RESTART => out.push(Ev::Shown),
                EV_END_FILE => {
                    let ef = unsafe { &*(e.data as *const EventEndFile) };
                    if ef.reason == 4 {
                        out.push(Ev::Failed(err(ef.error)));
                    }
                }
                _ => {}
            }
        }
        out
    }
    pub fn num(&self, k: &str) -> f64 {
        self.v.get(k).map_or(0.0, |v| v.num())
    }
    pub fn int(&self, k: &str) -> i64 {
        self.v.get(k).map_or(0, |v| v.int())
    }
    pub fn flag(&self, k: &str) -> bool {
        self.v.get(k).is_some_and(|v| v.flag())
    }
    pub fn str(&self, k: &str) -> &str {
        self.v.get(k).map_or("", |v| v.str())
    }
    pub fn seek(&self, t: f64) {
        self.cmd(&["seek", &format!("{t:.3}"), "absolute"]);
    }
    pub fn seek_rel(&self, d: f64) {
        self.cmd(&["seek", &format!("{d}"), "relative+exact"]);
    }
    pub fn toggle(&self) {
        // Sona gelmişse baştan başlat.
        if self.flag("eof-reached") {
            self.seek(0.0);
            self.set("pause", "no");
        } else {
            self.cmd(&["cycle", "pause"]);
        }
    }
    pub fn tracks(&self, kind: &str) -> Vec<Track> {
        let Some(l) = self.v.get("track-list") else { return vec![] };
        l.list()
            .iter()
            .filter(|t| t.get("type").str() == kind)
            .map(|t| {
                let rate = [t.get("hls-bitrate").int(), t.get("demux-bitrate").int(), t.get("program-bitrate").int()].into_iter().find(|v| *v > 0).unwrap_or(0);
                let mut s: Vec<String> = vec![];
                let lang = t.get("lang").str();
                if !lang.is_empty() {
                    s.push(lang_name(lang));
                }
                for k in ["title"] {
                    let x = t.get(k).str();
                    if !x.is_empty() {
                        s.push(x.into());
                    }
                }
                let h = t.get("demux-h").int();
                if kind == "video" {
                    if h > 0 {
                        s.push(format!("{}×{h}", t.get("demux-w").int()));
                    }
                    if rate > 0 {
                        s.push(fmt_rate(rate));
                    }
                } else if kind == "audio" {
                    match t.get("demux-channel-count").int() {
                        0 => {}
                        1 => s.push("Mono".into()),
                        2 => s.push("Stereo".into()),
                        6 => s.push("5.1".into()),
                        8 => s.push("7.1".into()),
                        n => s.push(format!("{n} kanal")),
                    }
                }
                s.push(t.get("codec").str().to_uppercase());
                if t.get("external").flag() && kind == "sub" {
                    s.push("harici".into());
                }
                let id = t.get("id").int();
                Track { id, kind: kind.into(), label: s.join(" · "), on: t.get("selected").flag(), second: t.get("main-selection").int() == 1, h, rate, cover: t.get("albumart").flag() || t.get("image").flag() }
            })
            .collect()
    }
    /// Gerçek bir hareketli görüntü var mı (albüm kapağı sayılmaz)?
    pub fn has_video(&self) -> bool {
        self.tracks("video").iter().any(|t| !t.cover)
    }
    pub fn has_picture(&self) -> bool {
        self.tracks("video").iter().any(|t| t.on)
    }
}
pub fn fmt_rate(b: i64) -> String {
    if b >= 1_000_000 { format!("{} Mb/sn", crate::util::fmt_num(b as f64 / 1e6, 1)) } else { format!("{} kb/sn", b / 1000) }
}
pub fn lang_name(c: &str) -> String {
    match c.split('-').next().unwrap_or(c) {
        "tr" | "tur" => "Türkçe",
        "en" | "eng" => "İngilizce",
        "de" | "ger" | "deu" => "Almanca",
        "fr" | "fre" | "fra" => "Fransızca",
        "es" | "spa" => "İspanyolca",
        "it" | "ita" => "İtalyanca",
        "ru" | "rus" => "Rusça",
        "ar" | "ara" => "Arapça",
        "ja" | "jpn" => "Japonca",
        "ko" | "kor" => "Korece",
        "zh" | "chi" | "zho" => "Çince",
        "pt" | "por" => "Portekizce",
        "az" | "aze" => "Azerbaycanca",
        "ku" | "kur" => "Kürtçe",
        "und" => "Belirtilmemiş",
        x => return x.to_uppercase(),
    }
    .into()
}
/// Ayarlardan altyazı seçenekleri. Hem başlangıçta hem canlı değişiklikte kullanılır.
pub fn sub_opts(s: &Settings) -> Vec<(String, String)> {
    let i = |k: &str, n: usize| (s.num(k, 0.0).max(0.0) as usize).min(n - 1);
    let boxed = s.num("altyazi_kutu", 0.0) > 0.0;
    [
        ("sub-scale", format!("{:.2}", s.num("altyazi_boyut", 1.0))),
        ("sub-pos", format!("{:.0}", s.num("altyazi_konum", 95.0))),
        ("sub-font", FONTS[i("altyazi_yazi", FONTS.len())].to_string()),
        ("sub-color", format!("#{:06X}", COLORS[i("altyazi_renk", COLORS.len())])),
        ("sub-bold", if s.num("altyazi_kalin", 0.0) > 0.0 { "yes" } else { "no" }.into()),
        ("sub-border-style", if boxed { "background-box" } else { "outline-and-shadow" }.into()),
        ("sub-outline-size", format!("{:.1}", if boxed { 4.0 } else { s.num("altyazi_kontur", 2.2) })),
        ("sub-back-color", if boxed { "#B0000000" } else { "#00000000" }.into()),
        ("sub-ass-override", if s.num("altyazi_zorla", 0.0) > 0.0 { "force" } else { "scale" }.into()),
        ("sub-codepage", PAGES[i("altyazi_kod", PAGES.len())].1.into()),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect()
}
pub fn render_opts(s: &Settings) -> Vec<(String, String)> {
    let (sc, ds, cs, deband) = match s.num("isleme", 1.0) as i32 {
        0 => ("bilinear", "bilinear", "bilinear", "no"),
        2 => ("ewa_lanczossharp", "mitchell", "ewa_lanczossoft", "yes"),
        _ => ("lanczos", "hermite", "spline36", "no"),
    };
    let on = |k: &str| s.num(k, 0.0) > 0.0;
    [
        ("scale", sc.to_string()),
        ("dscale", ds.into()),
        ("cscale", cs.into()),
        ("deband", if on("bant") { "yes" } else { deband }.into()),
        ("deinterlace", if on("tarama") { "yes" } else { "no" }.into()),
        ("hwdec", if s.num("donanim", 1.0) > 0.0 { "auto-safe" } else { "no" }.into()),
        ("af", if on("ses_esitle") { "lavfi=[dynaudnorm=f=250:g=15:p=0.9]" } else { "" }.into()),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect()
}
