//! Desteklenen dosya türleri.
use crate::dil::tr;
use crate::util::ext_of;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Jpeg,
    Png,
    Gif,
    Webp,
    Tiff,
    Ico,
    Heif,
    Jxl,
    Raw,
    Svg,
    Psd,
    Hdr,
    Pdf,
    /// Çizgi roman arşivi: her sayfası bir görüntü.
    Comic,
    /// Çizim programı dosyası; içindeki hazır birleşik görüntü gösterilir.
    Paint,
    Xcf,
    /// EMF, WMF ve EPS.
    Meta,
    Other,
    Video,
    Audio,
    Playlist,
    Unknown,
}
impl Kind {
    pub fn is_image(self) -> bool {
        !matches!(self, Kind::Video | Kind::Audio | Kind::Playlist | Kind::Unknown)
    }
    pub fn is_media(self) -> bool {
        matches!(self, Kind::Video | Kind::Audio)
    }
    /// Yakınlaştırınca yeniden çizilen türler.
    pub fn vector(self) -> bool {
        matches!(self, Kind::Svg | Kind::Pdf | Kind::Meta)
    }
    /// Sayfa sayfa gezilen belgeler.
    pub fn paged(self) -> bool {
        matches!(self, Kind::Pdf | Kind::Comic)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Jpeg => "JPEG",
            Kind::Png => "PNG",
            Kind::Gif => "GIF",
            Kind::Webp => "WebP",
            Kind::Tiff => "TIFF",
            Kind::Ico => tr("Simge", "Icon"),
            Kind::Heif => "HEIF / AVIF",
            Kind::Jxl => "JPEG XL",
            Kind::Raw => "RAW",
            Kind::Svg => "SVG",
            Kind::Psd => "Photoshop",
            Kind::Hdr => "HDR",
            Kind::Pdf => "PDF",
            Kind::Comic => tr("Çizgi roman", "Comic book"),
            Kind::Paint => tr("Çizim dosyası", "Drawing"),
            Kind::Xcf => "GIMP",
            Kind::Meta => tr("Vektör çizim", "Vector drawing"),
            Kind::Other => tr("Görüntü", "Picture"),
            Kind::Video => "Video",
            Kind::Audio => tr("Ses", "Sound"),
            Kind::Playlist => tr("Oynatma listesi", "Playlist"),
            Kind::Unknown => tr("Dosya", "File"),
        }
    }
}

pub const IMAGES: &[(Kind, &[&str])] = &[
    (Kind::Jpeg, &["jpg", "jpeg", "jpe", "jfif", "jfi", "jif", "mpo", "jps", "insp"]),
    (Kind::Png, &["png", "apng"]),
    (Kind::Gif, &["gif"]),
    (Kind::Webp, &["webp"]),
    (Kind::Tiff, &["tif", "tiff"]),
    (Kind::Ico, &["ico", "cur"]),
    (Kind::Heif, &["heic", "heics", "heif", "heifs", "hif", "avif", "avifs"]),
    (Kind::Jxl, &["jxl"]),
    (Kind::Svg, &["svg", "svgz"]),
    (Kind::Psd, &["psd", "psb"]),
    (Kind::Hdr, &["exr", "hdr", "rgbe"]),
    (Kind::Pdf, &["pdf", "ai"]),
    (Kind::Comic, &["cbz", "cbr", "cb7", "cbt"]),
    (Kind::Paint, &["kra", "ora", "procreate", "sketch"]),
    (Kind::Xcf, &["xcf"]),
    (Kind::Meta, &["emf", "wmf", "eps", "epsf"]),
    (
        Kind::Raw,
        &[
            "cr2", "cr3", "crw", "nef", "nrw", "arw", "sr2", "srf", "dng", "raf", "orf", "ori", "rw2", "raw", "rwl", "pef", "srw", "x3f", "3fr", "fff", "iiq", "erf", "mef", "mos", "mrw", "kdc", "dcr",
            "gpr", "ptx",
        ],
    ),
    (
        Kind::Other,
        &[
            "bmp", "dib", "rle", "jxr", "wdp", "hdp", "dds", "tga", "icb", "vda", "qoi", "pnm", "pbm", "pgm", "ppm", "pam", "pfm", "ff", "jp2", "j2k", "j2c", "jpf", "jpx", "jph", "pcx", "sgi", "rgb", "bw",
            "ras", "sun", "xbm", "xpm", "xwd", "dpx", "cin", "fits", "fit", "fts", "jls", "pic", "vbn", "wbmp",
        ],
    ),
];
pub const VIDEOS: &[&str] = &[
    "mp4", "m4v", "mov", "qt", "mkv", "webm", "avi", "wmv", "asf", "flv", "f4v", "mpg", "mpeg", "mpe", "m1v", "m2v", "mp2v", "vob", "ts", "m2ts", "mts", "tp", "trp", "3gp", "3g2", "ogv", "ogm", "rm", "rmvb",
    "divx", "xvid", "dv", "mxf", "gxf", "nut", "nsv", "y4m", "h264", "264", "h265", "265", "hevc", "av1", "ivf", "obu", "vc1", "wtv", "amv", "bik", "bk2", "smk", "roq", "fli", "flc", "mj2", "mjpg", "mjpeg",
    "insv", "lrv", "dav", "evo", "drc", "mk3d", "tod", "mod",
];
pub const AUDIOS: &[&str] = &[
    "mp3", "m4a", "m4b", "aac", "flac", "wav", "wave", "ogg", "oga", "opus", "wma", "aiff", "aif", "aifc", "ape", "wv", "tta", "tak", "mka", "ac3", "eac3", "dts", "dtshd", "thd", "mpc", "amr", "au", "snd",
    "caf", "dsf", "dff", "ra", "spx", "mp2", "mp1", "w64", "voc", "weba", "it", "xm", "s3m", "m4r", "mpa", "shn", "oma", "mlp",
];
pub const PLAYLISTS: &[&str] = &["m3u", "m3u8", "pls", "xspf"];
pub const SUBS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "smi", "ttml", "lrc"];

pub fn kind_of(p: &Path) -> Kind {
    let e = ext_of(p);
    let e = e.as_str();
    if let Some((k, _)) = IMAGES.iter().find(|(_, v)| v.contains(&e)) {
        *k
    } else if VIDEOS.contains(&e) {
        Kind::Video
    } else if AUDIOS.contains(&e) {
        Kind::Audio
    } else if PLAYLISTS.contains(&e) {
        Kind::Playlist
    } else {
        Kind::Unknown
    }
}
/// Uzantısı tanınmayan dosyanın türü ilk baytlarından anlaşılır.
pub fn kind_at(p: &Path) -> Kind {
    match kind_of(p) {
        Kind::Unknown => head(p).map_or(Kind::Unknown, |b| magic(&b)),
        k => k,
    }
}
/// Açıkça açılan dosya: içerik uzantıyla çelişiyorsa (MP4 adlı bir JPEG gibi) içeriğe inanılır.
pub fn kind_open(p: &Path) -> Kind {
    let k = kind_of(p);
    let m = head(p).map_or(Kind::Unknown, |b| magic(&b));
    if k == Kind::Unknown || m != Kind::Unknown && m.is_image() != k.is_image() && k != Kind::Playlist { m } else { k }
}
fn head(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(4096).read_to_end(&mut b).ok()?;
    Some(b)
}
/// İçinde görüntü ya da ses olmadığı baştan bilinen uzantılar: klasör listelenirken açılıp bakılmaz.
const NOT_MEDIA: &[&str] = &[
    "txt", "md", "log", "ini", "cfg", "conf", "json", "xml", "yml", "yaml", "toml", "csv", "tsv", "html", "htm", "css", "js", "jsx", "tsx", "c", "h", "cpp", "hpp", "cs", "java", "py", "rs", "go", "rb", "php", "sh", "ps1", "bat",
    "cmd", "sql", "db", "sqlite", "exe", "dll", "sys", "msi", "lnk", "url", "zip", "rar", "7z", "gz", "tar", "bz2", "xz", "iso", "cab", "jar", "apk", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "epub",
    "mobi", "ttf", "otf", "woff", "woff2", "xmp", "aae", "thm", "torrent", "part", "crdownload", "download", "tmp", "bak", "lock", "obj", "o", "lib", "pdb", "class", "pyc", "nfo", "sfv", "md5", "cue", "blend", "fbx", "stl",
];
pub fn worth_probing(ext: &str) -> bool {
    !NOT_MEDIA.contains(&ext) && !SUBS.contains(&ext)
}
/// Tür imzaları. Emin olunmayan içerik `Unknown` kalır.
pub fn magic(b: &[u8]) -> Kind {
    let at = |i: usize, s: &[u8]| b.get(i..i + s.len()) == Some(s);
    let k = crate::decode::sniff(b, Kind::Unknown);
    if !matches!(k, Kind::Unknown | Kind::Other) {
        return k;
    }
    if at(0, b"%PDF-") {
        Kind::Pdf
    } else if at(0, b"gimp xcf ") {
        Kind::Xcf
    } else if at(0, &[1, 0, 0, 0]) && at(40, b" EMF") || at(0, &[0xD7, 0xCD, 0xC6, 0x9A]) || at(0, &[0xC5, 0xD0, 0xD3, 0xC6]) || at(0, b"%!PS-Adobe") {
        Kind::Meta
    } else if at(0, &[0, 0, 1, 0]) && b.get(5) == Some(&0) && b.get(4).is_some_and(|n| *n > 0) && b.get(9) == Some(&0) {
        Kind::Ico
    } else if at(0, b"BM") && at(6, &[0; 4]) || at(0, b"DDS ") || at(0, b"II\xBC") || at(0, b"qoif") || at(0, b"\0\0\0\x0CjP  ") || at(0, b"\xFF\x4F\xFF\x51") || at(0, b"SDPX") || at(0, b"XPDS") || at(0, b"SIMPLE  =") || at(0, b"farbfeld") {
        Kind::Other
    } else if at(4, b"ftyp") {
        if at(8, b"M4A") || at(8, b"M4B") { Kind::Audio } else { Kind::Video }
    } else if at(0, b"RIFF") && at(8, b"WAVE") || at(0, b"ID3") || at(0, b"fLaC") || at(0, b"#!AMR") || at(0, b"FORM") && (at(8, b"AIFF") || at(8, b"AIFC")) || at(0, b"wvpk") || at(0, b"MAC ") || at(0, b"DSD ") {
        Kind::Audio
    } else if at(0, b"OggS") {
        if b.windows(6).any(|w| w == b"theora") { Kind::Video } else { Kind::Audio }
    } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) || at(0, b"RIFF") && at(8, b"AVI ") || at(0, b"FLV\x01") || at(0, &[0, 0, 1, 0xBA]) || at(0, &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) || at(0, b".RMF") || at(4, b"moov") || at(4, b"mdat") {
        Kind::Video
    } else if at(0, b"G") && at(188, b"G") && at(376, b"G") {
        Kind::Video
    } else if at(0, b"#EXTM3U") {
        Kind::Playlist
    } else if frames_mp3(b) {
        Kind::Audio
    } else {
        Kind::Unknown
    }
}
/// Etiketsiz MP3: art arda iki geçerli kare başlığı.
fn frames_mp3(b: &[u8]) -> bool {
    let len = |i: usize| -> Option<usize> {
        let h = b.get(i..i + 4)?;
        let (br, sr) = ((h[2] >> 4) as usize, (h[2] >> 2 & 3) as usize);
        if h[0] != 0xFF || h[1] & 0xFE != 0xFA || br == 0 || br == 15 || sr == 3 {
            return None; // yalnızca MPEG-1 Katman III
        }
        Some(144_000 * [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][br] / [44100, 48000, 32000][sr] + (h[2] >> 1 & 1) as usize)
    };
    len(0).is_some_and(|n| len(n).is_some())
}
pub fn all_exts() -> impl Iterator<Item = &'static str> {
    IMAGES.iter().flat_map(|(_, v)| v.iter()).chain(VIDEOS).chain(AUDIOS).chain(PLAYLISTS).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_is_recognised() {
        let mut ts = vec![0u8; 600];
        (ts[0], ts[188], ts[376]) = (b'G', b'G', b'G');
        for (b, k) in [
            (&b"%PDF-1.7"[..], Kind::Pdf), (b"\0\0\0\x20ftypisom", Kind::Video), (b"\0\0\0\x20ftypM4A ", Kind::Audio), (b"\0\0\0\x20ftypheic\0\0", Kind::Heif),
            (b"ID3\x03", Kind::Audio), (b"\x1a\x45\xdf\xa3", Kind::Video), (b"RIFF\0\0\0\0AVI ", Kind::Video), (b"\xff\xd8\xff\xe0", Kind::Jpeg), (&ts, Kind::Video),
            (b"#EXTM3U\n", Kind::Playlist), (b"Merhaba", Kind::Unknown), (b"", Kind::Unknown), (b"MZ\x90", Kind::Unknown), (b"PK\x03\x04", Kind::Unknown), (b"BMW hakkinda not", Kind::Unknown), (b"<html><svg", Kind::Svg),
        ] {
            assert_eq!(magic(b), k, "{:?}", String::from_utf8_lossy(&b[..b.len().min(12)]));
        }
    }
    #[test]
    fn each_extension_once() {
        let mut v: Vec<_> = all_exts().collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
    }
}
