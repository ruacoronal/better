//! Desteklenen dosya türleri.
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
        matches!(self, Kind::Svg | Kind::Pdf)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Jpeg => "JPEG",
            Kind::Png => "PNG",
            Kind::Gif => "GIF",
            Kind::Webp => "WebP",
            Kind::Tiff => "TIFF",
            Kind::Ico => "Simge",
            Kind::Heif => "HEIF / AVIF",
            Kind::Jxl => "JPEG XL",
            Kind::Raw => "RAW",
            Kind::Svg => "SVG",
            Kind::Psd => "Photoshop",
            Kind::Hdr => "HDR",
            Kind::Pdf => "PDF",
            Kind::Other => "Görüntü",
            Kind::Video => "Video",
            Kind::Audio => "Ses",
            Kind::Playlist => "Oynatma listesi",
            Kind::Unknown => "Dosya",
        }
    }
}

pub const IMAGES: &[(Kind, &[&str])] = &[
    (Kind::Jpeg, &["jpg", "jpeg", "jpe", "jfif", "mpo"]),
    (Kind::Png, &["png", "apng"]),
    (Kind::Gif, &["gif"]),
    (Kind::Webp, &["webp"]),
    (Kind::Tiff, &["tif", "tiff"]),
    (Kind::Ico, &["ico", "cur"]),
    (Kind::Heif, &["heic", "heif", "hif", "avif"]),
    (Kind::Jxl, &["jxl"]),
    (Kind::Svg, &["svg", "svgz"]),
    (Kind::Psd, &["psd", "psb"]),
    (Kind::Hdr, &["exr", "hdr", "rgbe"]),
    (Kind::Pdf, &["pdf", "ai"]),
    (
        Kind::Raw,
        &[
            "cr2", "cr3", "crw", "nef", "nrw", "arw", "sr2", "srf", "dng", "raf", "orf", "ori", "rw2", "raw", "rwl", "pef", "srw", "x3f", "3fr", "fff", "iiq", "erf", "mef", "mos", "mrw", "kdc", "dcr",
            "gpr",
        ],
    ),
    (
        Kind::Other,
        &[
            "bmp", "dib", "rle", "jxr", "wdp", "hdp", "dds", "tga", "icb", "vda", "qoi", "pnm", "pbm", "pgm", "ppm", "pam", "pfm", "ff", "jp2", "j2k", "j2c", "jpf", "jpx", "jph", "pcx", "sgi", "rgb", "bw",
            "ras", "sun", "xbm", "xpm", "xwd", "dpx", "cin", "fits", "fit", "fts", "jls", "pic", "ptx", "vbn", "wbmp",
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
    "caf", "dsf", "dff", "ra", "spx", "mp2", "mp1", "w64", "voc", "weba", "it", "xm", "s3m",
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
pub fn all_exts() -> impl Iterator<Item = &'static str> {
    IMAGES.iter().flat_map(|(_, v)| v.iter()).chain(VIDEOS).chain(AUDIOS).chain(PLAYLISTS).copied()
}
