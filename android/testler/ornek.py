"""Öykünücüye deneme galerisi kurar: python testler/ornek.py <örnek klasörü> [seri]
Örnek JPEG'lere çekim tarihi, kamera, konum ve yön yazılır; gerçek kişisel dosya kullanılmaz."""
import struct, sys, subprocess, tempfile, os, datetime, shutil

def exif(date, make="", model="", gps=None, orient=1):
    """Küçük bir TIFF başlığı (büyük uçlu)."""
    def ifd(tags, base):
        n = len(tags); head = 2 + n * 12 + 4; data = b""; out = struct.pack(">H", n)
        for t, ty, cnt, v in sorted(tags):
            if len(v) <= 4: out += struct.pack(">HHI", t, ty, cnt) + v.ljust(4, b"\0")
            else:
                out += struct.pack(">HHII", t, ty, cnt, base + head + len(data)); data += v + (b"\0" if len(v) % 2 else b"")
        return out + b"\0\0\0\0" + data
    a = lambda s: (2, len(s) + 1, s.encode() + b"\0")
    long = lambda v: (4, 1, struct.pack(">I", v))
    rat = lambda *v: (5, len(v), b"".join(struct.pack(">II", int(x * 1000), 1000) for x in v))
    d = date.strftime("%Y:%m:%d %H:%M:%S")
    sub = [(0x9003, *a(d)), (0x829A, *rat(0.008)), (0x829D, *rat(1.8)), (0x8827, 3, 1, struct.pack(">H", 200)), (0x920A, *rat(6.9))]
    base = [(0x0132, *a(d)), (0x0112, 3, 1, struct.pack(">H", orient))]
    if make: base += [(0x010F, *a(make)), (0x0110, *a(model))]
    g = []
    if gps:
        dms = lambda v: (int(v), int(v * 60 % 60), v * 3600 % 60)
        g = [(1, *a("N")), (2, *rat(*dms(gps[0]))), (3, *a("E")), (4, *rat(*dms(gps[1])))]
    size = len(ifd(base + [(0x8769, *long(0))] + ([(0x8825, *long(0))] if g else []), 8))
    s = ifd(sub, 8 + size)
    main = base + [(0x8769, *long(8 + size))] + ([(0x8825, *long(8 + size + len(s)))] if g else [])
    t = b"MM\0*\0\0\0\x08" + ifd(main, 8) + s + (ifd(g, 8 + size + len(s)) if g else b"")
    return b"\xff\xe1" + struct.pack(">H", len(t) + 8) + b"Exif\0\0" + t

def put(src, dst, **k):
    b = open(src, "rb").read(); i = 2
    while b[i] == 0xFF and 0xE0 <= b[i + 1] <= 0xEF: i += 2 + struct.unpack(">H", b[i + 2:i + 4])[0]
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    open(dst, "wb").write(b[:2] + exif(**k) + b[i:])

if __name__ == "__main__":
    src = sys.argv[1]; seri = sys.argv[2] if len(sys.argv) > 2 else "emulator-5584"
    adb = lambda *a: subprocess.run(["adb", "-s", seri, *a], check=True, stdout=subprocess.DEVNULL, env={**os.environ, "MSYS_NO_PATHCONV": "1"})
    d = tempfile.mkdtemp(); now = datetime.datetime.now().replace(hour=11, minute=5, second=0, microsecond=0); D = datetime.timedelta
    w = lambda n: f"{src}/duvar-{n:02}.jpg"
    days = [0, 0, 0, 1, 1, 3, 9, 9, 9, 40, 41, 75, 75, 130, 365, 365, 366, 730, 731, 1095]
    for i, x in enumerate(days):
        if i == 1: continue  # küçük ve boş örnek
        cam = [("Google", "Pixel 9"), ("samsung", "SM-S931B"), ("Apple", "iPhone 16")][i % 3]
        put(w(i + 1), f"{d}/DCIM/Camera/IMG_{i:04}.jpg", date=now - D(days=x, minutes=i), make=cam[0], model=cam[1], gps=(41.0082, 28.9784) if i % 2 == 0 else None, orient=6 if i == 5 else 1)
    put(w(4), f"{d}/Pictures/Tatil/IMG_0003 (1).jpg", date=now - D(days=1, minutes=3), make="Google", model="Pixel 9")
    shutil.copy(f"{d}/DCIM/Camera/IMG_0006.jpg", f"{d}/Pictures/Tatil/kopya.jpg")
    for i in (9, 12): put(w(i), f"{d}/Pictures/Screenshots/Screenshot_{i}.jpg", date=now - D(days=i))
    put(f"{src}/buyuk-24mp.jpg", f"{d}/DCIM/Camera/BUYUK_24MP.jpg", date=now - D(days=2), make="Google", model="Pixel 9 Pro")
    os.makedirs(f"{d}/Movies", exist_ok=True); os.makedirs(f"{d}/Download", exist_ok=True)
    shutil.copy(f"{src}/video-hd.mp4", f"{d}/DCIM/Camera/VID_0001.mp4"); shutil.copy(f"{src}/anim.gif", f"{d}/Download/anim.gif"); shutil.copy(f"{src}/altyazi.srt", f"{d}/Download/altyazi.srt")
    for p in os.listdir(d): adb("push", f"{d}/{p}", "/sdcard/")
    adb("shell", "content call --method scan_volume --uri content://media --arg external_primary")
    shutil.rmtree(d); print("tamam")
