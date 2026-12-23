"""Better'ın taşınabilir paketini hazırlar.

    python paketle.py <libmpv-2.dll yolu> [LGPL metni yolu]

    python paketle.py denetle

İkinci kullanım, son paketten sonra kaynağın değişip değişmediğini içeriğe bakarak söyler.

Çıktı: dagitim/Better/, dagitim/Better-X.Y.Z-x64.zip ve dagitim/Better-Kurulum-X.Y.Z.exe (sürüm Cargo.toml'dan okunur)
"""
import ctypes as C, hashlib, json, os, re, shutil, struct, subprocess, sys, zipfile, zlib
from pathlib import Path

KOK = Path(__file__).resolve().parent
# Sürüm tek yerde, Cargo.toml dosyasında durur.
AD = re.search(r'^version = "([\d.]+)"', (KOK / "Cargo.toml").read_text("utf-8"), re.M)[1]
SURUM = tuple(int(x) for x in AD.split(".")) + (0,)
MANIFEST = b"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
<longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
</windowsSettings></application></assembly>"""


def dugum(ad, deger=b"", metin=False, ic=()):
    """VERSIONINFO ağacının bir düğümü (4 bayta hizalı)."""
    hiza = lambda b: b + b"\0" * (-len(b) % 4)
    bas = hiza(struct.pack("<HHH", 0, len(deger) // (2 if metin else 1), int(metin)) + (ad + "\0").encode("utf-16le"))
    b = bas + deger
    for c in ic:
        b = hiza(b) + c
    return struct.pack("<H", len(b)) + b[2:]


def surum_bilgisi():
    a, b, c, d = SURUM
    sabit = struct.pack("<13I", 0xFEEF04BD, 0x10000, a << 16 | b, c << 16 | d, a << 16 | b, c << 16 | d, 0x3F, 0, 0x40004, 1, 0, 0, 0)
    alan = {"CompanyName": "Better", "FileDescription": "Better", "FileVersion": AD, "InternalName": "Better", "OriginalFilename": "Better.exe", "ProductName": "Better", "ProductVersion": AD}
    s = [dugum(k, (v + "\0").encode("utf-16le"), True) for k, v in alan.items()]
    return dugum("VS_VERSION_INFO", sabit, ic=[
        dugum("StringFileInfo", ic=[dugum("041f04b0", ic=s)]),
        dugum("VarFileInfo", ic=[dugum("Translation", struct.pack("<HH", 0x41F, 0x4B0))]),
    ])


def kaynak_yaz(exe, ico):
    """Simge, sürüm ve manifesti derlenmiş exe'ye ekler."""
    k = C.WinDLL("kernel32", use_last_error=True)
    k.BeginUpdateResourceW.restype = C.c_void_p
    k.BeginUpdateResourceW.argtypes = [C.c_wchar_p, C.c_int]
    k.UpdateResourceW.argtypes = [C.c_void_p, C.c_void_p, C.c_void_p, C.c_ushort, C.c_char_p, C.c_uint]
    k.EndUpdateResourceW.argtypes = [C.c_void_p, C.c_int]
    h = k.BeginUpdateResourceW(str(exe), 0)
    if not h:
        raise C.WinError(C.get_last_error())

    def koy(tur, no, veri, dil=0x41F):
        if not k.UpdateResourceW(h, tur, no, dil, veri, len(veri)):
            raise C.WinError(C.get_last_error())

    b = ico.read_bytes()
    n = struct.unpack_from("<H", b, 4)[0]
    grup = struct.pack("<HHH", 0, 1, n)
    for i in range(n):
        w, hh, renk, _, duzlem, bit, boy, yer = struct.unpack_from("<BBBBHHII", b, 6 + 16 * i)
        koy(3, i + 1, b[yer:yer + boy])
        grup += struct.pack("<BBBBHHIH", w, hh, renk, 0, duzlem, bit, boy, i + 1)
    koy(14, 1, grup)
    koy(16, 1, surum_bilgisi())
    koy(24, 1, MANIFEST)
    if not k.EndUpdateResourceW(h, 0):
        raise C.WinError(C.get_last_error())


def lisanslar(hedef):
    """Derlemeye giren Rust kütüphanelerinin lisans metinleri."""
    m = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", "x86_64-pc-windows-gnu"], cwd=KOK, capture_output=True, check=True).stdout)
    var = {n["id"] for n in m["resolve"]["nodes"]}
    o, gorulen = [], {}
    for p in sorted(m["packages"], key=lambda p: p["name"]):
        if p["id"] not in var or p["name"] == "better":
            continue
        o.append(f"{p['name']} {p['version']}  ({p['license'] or 'bkz. metin'})  {p['repository'] or ''}")
        for f in sorted(Path(p["manifest_path"]).parent.iterdir()):
            if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
                gorulen.setdefault(f.read_text("utf-8", "replace").strip(), []).append(p["name"])
    t = "Better'da kullanılan Rust kütüphaneleri\n\n" + "\n".join(o)
    for metin, adlar in gorulen.items():
        t += "\n\n" + "=" * 78 + "\n" + ", ".join(sorted(set(adlar))) + "\n" + "=" * 78 + "\n" + metin
    hedef.write_text(t, "utf-8")
    return len(o)


def lzms(b):
    """Windows'un yerleşik LZMS sıkıştırması."""
    k = C.WinDLL("cabinet", use_last_error=True)
    h, n = C.c_void_p(), C.c_size_t()
    if not k.CreateCompressor(5, None, C.byref(h)):
        raise C.WinError(C.get_last_error())
    o = C.create_string_buffer(len(b) + len(b) // 8 + 65536)
    if not k.Compress(h, b, C.c_size_t(len(b)), o, C.c_size_t(len(o)), C.byref(n)):
        raise C.WinError(C.get_last_error())
    k.CloseCompressor(h)
    return o.raw[:n.value]


def kurulum(d, cikti):
    """Better.exe'nin sonuna diğer dosyaları ekler (düzen: src/kur.rs)."""
    exe = (d / "Better.exe").read_bytes()
    o, dizin = bytearray(exe), bytearray()
    for p in sorted(p for p in d.rglob("*") if p.is_file() and p.name != "Better.exe"):
        b = p.read_bytes()
        s, ad = lzms(b), str(p.relative_to(d)).encode()
        dizin += struct.pack("<H", len(ad)) + ad + struct.pack("<QQQI", len(o), len(s), len(b), zlib.crc32(b))
        o += s
    son = struct.pack("<QQ", len(o), len(exe)) + b"BTRKUR01"
    cikti.write_bytes(o + dizin + son)


def yolsuz():
    """Derleyen kişinin klasör yolları exe'nin içine yazılmasın."""
    ev = Path.home()
    es = [(KOK, "better"), (Path(os.environ.get("CARGO_HOME", ev / ".cargo")), "cargo"), (Path(os.environ.get("RUSTUP_HOME", ev / ".rustup")), "rustup"), (ev, "ev")]
    # rustc en son eşleşeni kullanır: genel olan başta, özel olan sonda.
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(f"--remap-path-prefix={a}={b}" for a, b in reversed(es))


def kaynaklar():
    """Pakete giren her dosyanın içerik özeti. Tarihe bakılmaz: dosyaya dokunmak değişiklik sayılmaz."""
    v = [KOK / x for x in ("Cargo.toml", "Cargo.lock", "paketle.py", "BENIOKU.md", "MANUAL.md", "CHANGELOG.md")]
    v += [p for a in ("src", "varlik") for p in (KOK / a).rglob("*") if p.is_file()]
    return {p.relative_to(KOK).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(v)}


def denetle():
    kayit, ku = KOK / f"dagitim/kaynak-{AD}.json", KOK / f"dagitim/Better-Kurulum-{AD}.exe"
    if not kayit.exists() or not ku.exists():
        sys.exit(f"UYARI: {AD} henüz paketlenmemiş")
    eski, yeni = json.loads(kayit.read_text("utf-8")), kaynaklar()
    fark = sorted(p for p in eski.keys() | yeni.keys() if eski.get(p) != yeni.get(p))
    if fark:
        sys.exit("UYARI: paketten sonra değişen kaynak var, yeniden paketleyin:\n  " + "\n  ".join(fark))
    print(f"{AD} paketi kaynakla aynı ({len(yeni)} dosya)")


def main():
    if sys.argv[1:] == ["denetle"]:
        return denetle()
    yolsuz()
    dll = Path(sys.argv[1])
    hedef = Path(os.environ.get("CARGO_TARGET_DIR", KOK / "target")) / "release"
    ico = hedef / "better.ico"
    # Simge, programın kendi SVG çözücüsü ve ICO yazıcısıyla üretilir.
    subprocess.run(["cargo", "build", "--release", "--features", "arac"], cwd=KOK, check=True)
    shutil.copy2(dll, hedef / "libmpv-2.dll") if not (hedef / "libmpv-2.dll").exists() else None
    subprocess.run([hedef / "Better.exe", "simge", KOK / "varlik/simge.svg", ico], check=True)
    once = kaynaklar()
    subprocess.run(["cargo", "build", "--release"], cwd=KOK, check=True)

    d = KOK / "dagitim/Better"
    (d / "lisanslar").mkdir(parents=True, exist_ok=True)
    shutil.copy2(hedef / "Better.exe", d / "Better.exe")
    kaynak_yaz(d / "Better.exe", ico)
    shutil.copy2(dll, d / "libmpv-2.dll")
    shutil.copy2(KOK / "BENIOKU.md", d / "BENIOKU.md")
    shutil.copy2(KOK / "MANUAL.md", d / "MANUAL.md")
    shutil.copy2(KOK / "CHANGELOG.md", d / "CHANGELOG.md")
    shutil.copy2(KOK / "varlik/Inter-OFL.txt", d / "lisanslar/Inter.txt")
    shutil.copy2(KOK / "varlik/Phosphor-LICENSE.txt", d / "lisanslar/Phosphor.txt")
    n = lisanslar(d / "lisanslar/Rust-kutuphaneleri.txt")
    not_ = ("libmpv-2.dll: mpv ve FFmpeg, GNU LGPL 2.1 veya sonrası.\n"
            "Derleme: https://github.com/zhongfly/mpv-winbuild (mpv-dev-lgpl-x86_64-20261221-git-af4a2cd749)\n"
            "Kaynak: https://github.com/mpv-player/mpv ve https://git.ffmpeg.org/ffmpeg.git\n"
            "Kütüphane ayrı dosyadadır; kendi derlemenizle değiştirebilirsiniz.\n")
    if len(sys.argv) > 2:
        not_ += "\n" + Path(sys.argv[2]).read_text("utf-8", "replace")
    (d / "lisanslar/mpv-FFmpeg.txt").write_text(not_, "utf-8")

    z = KOK / f"dagitim/Better-{AD}-x64.zip"
    with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as f:
        for p in sorted(d.rglob("*")):
            f.write(p, p.relative_to(d.parent))
    ku = KOK / f"dagitim/Better-Kurulum-{AD}.exe"
    kurulum(d, ku)
    if kaynaklar() != once:
        sys.exit("UYARI: paketleme sürerken kaynak değişti, yeniden paketleyin")
    (KOK / f"dagitim/kaynak-{AD}.json").write_text(json.dumps(once, indent=1), "utf-8")
    print(f"kurulum {ku.stat().st_size / 2**20:.1f} MB")
    print(f"{n} kütüphane lisansı, paket {z.stat().st_size / 2**20:.1f} MB")


main()
