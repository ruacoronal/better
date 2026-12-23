"""Gizli pencerede uçtan uca akışlar: seçim, kaydetme, çekim bilgisi, toplu iş, eş dosyalar, geri alma, kapanış, ekran değişimi,
aygıt kaybı, okunamayan kayıtlar, video karesi, oynatma.

Kullanım:
    cargo build --release --features arac
    python testler/pencere.py target/release/Better.exe [-j4] [deneme adı…]

-j4 denemeleri dört ayrı süreçte, programın ayrı birer kopyasıyla yürütür.

Pencere ekranın dışında açılır; fare ve klavye kullanılmaz, komutlar pencere iletisiyle gider. Bütün dosyalar geçici bir
klasörde üretilir, kullanıcının ayar ve geçmişine dokunulmaz. Silme denemesi geri alındığı için çöp kutusunda iz kalmaz.
"""
import ctypes as C, ctypes.wintypes as W, hashlib, os, re, shutil, struct, subprocess, sys, tempfile, time, zlib

u, k = C.WinDLL("user32"), C.WinDLL("kernel32")
u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
u.SendMessageTimeoutW.argtypes = [W.HWND, W.UINT, W.WPARAM, C.c_void_p, W.UINT, W.UINT, C.c_void_p]
k.OpenProcess.restype = W.HANDLE
k.TerminateProcess.argtypes = k.WaitForSingleObject.argtypes = [W.HANDLE, W.DWORD]
k.CloseHandle.argtypes = [W.HANDLE]
k.QueryFullProcessImageNameW.argtypes = [W.HANDLE, W.DWORD, W.LPWSTR, C.c_void_p]
k.CreateFileW.restype = W.HANDLE
k.CreateFileW.argtypes = [W.LPCWSTR, W.DWORD, W.DWORD, C.c_void_p, W.DWORD, W.DWORD, W.HANDLE]
k.K32EnumProcessModules.argtypes = [W.HANDLE, C.c_void_p, W.DWORD, C.c_void_p]
k.K32GetModuleFileNameExW.argtypes = [W.HANDLE, W.HMODULE, W.LPWSTR, W.DWORD]
HOME, RIGHT, INSERT, DELETE, ENTER, F2 = 0x24, 0x27, 0x2D, 0x2E, 0x0D, 0x71
EXE = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else sys.exit(__doc__)
sys.argv[2:], IS = [x for x in sys.argv[2:] if not x.startswith("-j")], int(next((x[2:] for x in sys.argv if x.startswith("-j")), 1))
hata = 0


def benim(pid):
    """Süreç bu denemenin programı mı? Başka yerden açılmış bir Better'a dokunulmaz."""
    if not (h := k.OpenProcess(0x1000, False, pid)):
        return False
    ad, n = C.create_unicode_buffer(600), W.DWORD(600)
    k.QueryFullProcessImageNameW(h, 0, ad, C.byref(n))
    k.CloseHandle(h)
    return os.path.normcase(ad.value) == os.path.normcase(EXE)


def pencereler():
    v = {}

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def bak(h, _):
        p, ad = W.DWORD(), C.create_unicode_buffer(40)
        u.GetClassNameW(h, ad, 40)
        u.GetWindowThreadProcessId(h, C.byref(p))
        if ad.value == "BetterPencere" and benim(p.value):
            v[p.value] = h
        return True

    u.EnumWindows(bak, 0)
    return v


ONCEKI = set(pencereler())  # kullanıcının açık pencerelerine dokunulmaz


def bekle(f, sure=10.0):
    son = time.time() + sure
    while time.time() < son:
        if r := f():
            return r
        time.sleep(0.05)
    return f()


class Veri(C.Structure):
    _fields_ = [("d", C.c_size_t), ("n", W.DWORD), ("p", C.c_void_p)]


class App:
    def __init__(s, *arg, h=None, pid=None, **ortam):
        s.p = None
        if h:
            s.h, s.pid = h, pid
            return
        e = dict(os.environ, BETTER_ARKADA="1", BETTER_AYAR=f"{D}\\ayar", BETTER_KITAPLIK=ortam.pop("KITAP", f"{D}\\yok"), BETTER_KAYIT="Software\\BetterTest", BETTER_DIL="1", **ortam)
        ara = float(e.pop("ARA", 1.2))
        e.pop("BETTER_YENIDEN", None)
        os.makedirs(f"{D}\\gunluk", exist_ok=True)
        s.gunluk = f"{D}\\gunluk\\{time.time_ns()}.txt"
        with open(s.gunluk, "w") as f:
            s.p = subprocess.Popen([EXE, *arg], env=e, stderr=f)
        s.pid = s.p.pid
        s.h = bekle(lambda: pencereler().get(s.pid))
        assert s.h, "pencere açılmadı"
        u.SetWindowPos(s.h, None, -30000, -30000, 1280, 820, 0x14)
        time.sleep(ara)

    def cmd(s, t):
        b = t.encode()
        d, r = Veri(0, len(b), C.cast(C.create_string_buffer(b, len(b)), C.c_void_p)), C.c_ssize_t(-9)
        u.SendMessageTimeoutW(s.h, 0x4A, 0, C.byref(d), 0, 8000, C.byref(r))
        return r.value

    def act(s, t, ara=0.4):
        assert bekle(lambda: s.cmd("act " + t) == 1, 4), f"düğme yok: {t}"
        time.sleep(ara)

    def key(s, n, ara=0.3):
        u.PostMessageW(s.h, 0x100, ord(n) if isinstance(n, str) else n, 0)
        time.sleep(ara)

    def surukle(s, a, b, ara=0.3):
        lp = lambda p: (int(p[1]) & 0xFFFF) << 16 | int(p[0]) & 0xFFFF
        u.PostMessageW(s.h, 0x200, 0, lp(a))
        u.PostMessageW(s.h, 0x201, 1, lp(a))
        for i in range(1, 5):
            u.PostMessageW(s.h, 0x200, 1, lp([a[k] + (b[k] - a[k]) * i / 4 for k in (0, 1)]))
        u.PostMessageW(s.h, 0x202, 0, lp(b))
        time.sleep(ara)

    def text(s, t):
        for c in t:
            u.PostMessageW(s.h, 0x100, 0xE7, 0)  # Windows her harften önce bir tuş iletisi gönderir
            u.PostMessageW(s.h, 0x102, ord(c), 0)
        time.sleep(0.4)

    def sec(s, n, ara=0.2):
        """Izgarada baştan n öğeyi seçer."""
        s.key("G", 0.8)
        s.key(HOME)
        for _ in range(n):
            s.key(INSERT, ara)
            s.key(RIGHT, ara)

    def ileti(s):
        """Ekrandaki bildirim."""
        n = os.path.getsize(s.gunluk)
        s.cmd("dok")
        with open(s.gunluk, encoding="utf-8", errors="replace") as f:
            f.seek(n)
            m = re.search(r'toast=Some\("(.*?)"\)', f.read())
        return m[1] if m else ""

    def dok(s):
        n = os.path.getsize(s.gunluk)
        s.cmd("dok")
        with open(s.gunluk, encoding="utf-8", errors="replace") as f:
            f.seek(n)
            return f.read().removeprefix("dok ")

    def gorunen(s):
        """Izgarada görünen dosyalar, sırayla."""
        m = re.search(r"vis=\[(.*?)\]", s.dok())
        return re.findall(r'"(.*?)"', m[1]) if m else None

    def moduller(s):
        h, v, n = k.OpenProcess(0x410, False, s.pid), (W.HMODULE * 1024)(), W.DWORD()
        k.K32EnumProcessModules(h, v, C.sizeof(v), C.byref(n))
        r = []
        for m in v[: n.value // C.sizeof(W.HMODULE)]:
            ad = C.create_unicode_buffer(600)
            k.K32GetModuleFileNameExW(h, m, ad, 600)
            r.append(ad.value)
        k.CloseHandle(h)
        return r

    def bitsin(s, sure=60):
        time.sleep(0.3)
        return bekle(lambda: s.cmd("jobs") == 0, sure)

    def iste_kapat(s):
        u.PostMessageW(s.h, 0x10, 0, 0)

    def kapandi(s, sure=10):
        h = k.OpenProcess(0x100000, False, s.pid)
        r = not h or k.WaitForSingleObject(h, int(sure * 1000)) == 0
        h and k.CloseHandle(h)
        return r

    def kapat(s):
        s.iste_kapat()
        if not s.kapandi(6):
            durdur(s.pid)
            ok("pencere kapandı", False)


def durdur(pid):
    if pid not in ONCEKI and (h := k.OpenProcess(1, False, pid)):
        k.TerminateProcess(h, 1)
        k.CloseHandle(h)


def ok(ad, c, ek=""):
    global hata
    hata += not c
    print("  tamam " if c else "  HATA  ", ad, "" if c else ek, flush=True)


def png(p, w=900, h=600, renk=(40, 90, 200), exif=b""):
    par = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    satir = b"\0" + b"".join(bytes((c + x * 5 // 7) % 256 for c in renk) for x in range(w))
    with open(p, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + par(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + (exif and par(b"eXIf", exif)) + par(b"IDAT", zlib.compress(satir * h, 1)) + par(b"IEND", b""))


def tiff(p, n):
    """n sayfalı, 8×8 sıkıştırılmamış TIFF."""
    b, son = bytearray(b"II*\0\0\0\0\0"), 4
    for i in range(n):
        veri = len(b)
        b += bytes([40 * i + 20]) * 192
        bit = len(b)
        b += struct.pack("<3H", 8, 8, 8)
        ifd = len(b)
        struct.pack_into("<I", b, son, ifd)
        alan = [(256, 4, 1, 8), (257, 4, 1, 8), (258, 3, 3, bit), (259, 3, 1, 1), (262, 3, 1, 2), (273, 4, 1, veri), (277, 3, 1, 3), (278, 4, 1, 8), (279, 4, 1, 192)]
        b += struct.pack("<H", len(alan)) + b"".join(struct.pack("<HHII", *a) for a in alan)
        son = len(b)
        b += b"\0\0\0\0"
    open(p, "wb").write(b)


def y4m(p, sn=20, w=160, h=96):
    with open(p, "wb") as f:
        f.write(f"YUV4MPEG2 W{w} H{h} F25:1 Ip A1:1 C420jpeg\n".encode())
        for i in range(sn * 25):
            f.write(b"FRAME\n" + bytes([i % 200 + 20]) * (w * h) + b"\x80" * (w * h // 2))


def wav(p, sn=20):
    n = sn * 8000
    with open(p, "wb") as f:
        f.write(b"RIFF" + struct.pack("<I", 36 + n) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, 8000, 8000, 1, 8) + b"data" + struct.pack("<I", n) + bytes([100, 156]) * (n // 2))


class Kilit:
    """Dosyayı başka bir program tutuyormuş gibi kapatır."""

    def __init__(s, p):
        s.p = p

    def __enter__(s):
        s.h = k.CreateFileW(s.p, 0x80000000, 0, None, 3, 0, None)
        assert s.h not in (None, W.HANDLE(-1).value), "kilitlenemedi"

    def __exit__(s, *_):
        k.CloseHandle(s.h)


def ls(p):
    return sorted(x for x in os.listdir(p) if os.path.isfile(f"{p}\\{x}"))


def oz(p):
    return hashlib.md5(open(p, "rb").read()).hexdigest()


def fotolar(n, **a):
    for i in range(n):
        png(f"{D}\\f{i + 1:02}.png", renk=(30 * i % 250, 90, 200), **a)


def artik():
    return [f"{a}\\{x}" for a, _, v in os.walk(D) for x in v if ".better-" in x]


# ---------------------------------------------------------------- denemeler
def secim():
    """Aramanın ve yıldız süzgecinin gizlediği fotoğraflara dokunulmaz."""
    fotolar(5)
    puan = f"{D}\\ayar\\Better\\puanlar.tsv"
    oku = lambda: {s.split("\t")[0].split("\\")[-1]: s.split("\t")[1] for s in open(puan, encoding="utf-8").read().splitlines()}
    a = App(f"{D}\\f01.png")
    a.sec(3)
    a.text("f02")
    a.act("Menu(Rate)")
    a.act("Stars(4)")
    ok("aramadan sonra yalnızca görünen puanlandı", oku() == {"f02.png": "4"}, oku())
    a.kapat()
    with open(puan, "w", encoding="utf-8") as f:
        f.write("".join(f"{D}\\f0{i}.png\t{i}\n" for i in range(1, 6)))
    a = App(f"{D}\\f01.png", BETTER_SEC=H)
    a.sec(5)
    a.act("Menu(Sort)")
    a.act("RateMin(4)")
    a.act("Menu(CopyTo)")
    a.act("SendTo(false, None)")
    a.bitsin()
    ok("süzgeçten sonra yalnızca görünen kopyalandı", ls(H) == ["f04.png", "f05.png"], ls(H))
    a.kapat()
    with open(puan, "w", encoding="utf-8") as f:
        f.write("".join(f"{D}\\f0{i}.png\t1\n" for i in range(1, 6)))
    a = App(f"{D}\\f01.png")
    a.sec(5)
    a.act("Menu(Sort)")
    a.act("RateMin(5)")
    a.key(DELETE, 1.5)
    ok("hiçbir şey görünmüyorken silme bir şey silmez", len(ls(D)) == 5, ls(D))
    a.cmd("act Undo")  # hatalı sürümde çöpe giden deneme dosyaları geri gelsin
    a.bitsin()
    a.kapat()


def kaydet():
    """Özgün dosyanın yerine yazılmaz, aynı anda biten işler birbirini ezmez."""
    fotolar(1)
    p = f"{D}\\f01.png"
    h = oz(p)
    a = App(p, BETTER_HEDEF=p.upper())
    a.key("E", 0.6)
    a.act("Export", 1.5)
    ok("özgün dosya aynı", oz(p) == h)
    a.act("Panel(Tools)")
    for _ in range(4):
        a.cmd("act Tool(Quick(Jpeg)")
    a.bitsin()
    v = [x for x in ls(D) if x.endswith(".jpg")]
    ok("dört iş dört dosya", len(v) == 4, v)
    a.kapat()


def cekim():
    """Hızlı dönüştürme ve boyut küçültme çekim bilgisini korur; ayar kapalıysa yazmaz."""
    model = b"Deneme 5\0"
    p = f"{D}\\f01.png"
    png(p, exif=b"II*\0\x08\0\0\0" + struct.pack("<HHHII", 1, 0x110, 2, len(model), 26) + b"\0\0\0\0" + model)
    a = App(p)
    var = lambda x: model in open(f"{D}\\{x}", "rb").read()

    def yap(dugme):
        once = set(ls(D))
        a.act(dugme)
        a.bitsin()
        return next(iter(set(ls(D)) - once), None)

    a.act("Panel(Tools)")
    h = yap("Tool(Quick(Jpeg)")
    ok("hızlı dönüştürme koruyor", h and var(h), h)
    a.kapat()
    a = App(f"{D}\\{h}")
    a.act("Panel(Tools)")
    k = yap("Tool(Under(")
    ok("boyut küçültme koruyor", k and var(k), k)
    a.key("E", 0.5)
    a.act("ExMeta(false)")
    a.act("Panel(Tools)")
    k = yap("Tool(Under(")
    ok("ayar kapalıyken yazmıyor", k and not var(k), k)
    a.kapat()


def duzenle():
    """Düzenleme geri alınır ve yinelenir, özgün dosya değişmez; örtülen fotoğrafın kopyasında üst veri kalmaz; toplu işte hazır ayar."""
    model = b"Deneme 5\0"
    p = f"{D}\\f01.png"
    png(p, exif=b"II*\0\x08\0\0\0" + struct.pack("<HHHII", 1, 0x110, 2, len(model), 26) + b"\0\0\0\0" + model)
    fotolar_oz = oz(p)
    a = App(p, BETTER_HEDEF=f"{H}\\k.png")

    def kopya():
        a.act("Panel(Edit)", 0.5)
        a.act("ExFmt(Png)")
        a.act("Export")
        a.bitsin()
        v = [f"{H}\\{x}" for x in ls(H)]
        r = [(open(x, "rb").read()) for x in v]
        for x in v:
            os.remove(x)
        a.act("Panel(Edit)", 0.4)
        return r[0] if r else b""

    boy = lambda b: struct.unpack(">II", b[16:24])
    duz = kopya()
    ok("düzenlemesiz kopya özgün boyda ve bilgili", boy(duz) == (900, 600) and model in duz)
    a.act("Panel(Edit)", 0.4)
    a.act("Ed(Preset(2))")
    a.act("Panel(Edit)", 0.4)
    siyah = kopya()
    ok("hazır ayar çıktıya işledi", siyah != duz and model in siyah)
    a.act("Crop", 0.6)
    a.act("CropRatio(2)")
    a.act("SlReset(Angle)")
    a.act("Ed(CropOk)", 0.8)
    kare = boy(kopya())
    ok("kırpma uygulandı", kare[0] == kare[1] < 600, kare)
    a.act("Panel(Edit)", 0.4)
    a.act("Ed(Undo)")
    a.act("Ed(Undo)")
    a.act("Panel(Edit)", 0.4)
    ok("iki geri alma özgün hâle döndü", kopya() == duz)
    a.act("Panel(Edit)", 0.4)
    a.act("Ed(Redo)")
    a.act("Panel(Edit)", 0.4)
    ok("yinele", kopya() == siyah)
    a.key("M", 0.6)
    a.act("Ed(Shape(Solid))")
    a.act("Ed(Add)")
    a.act("Panel(Mark)", 0.4)
    ortulu = kopya()
    ok("örtülü kopyada çekim bilgisi yok", len(ortulu) > 99 and model not in ortulu and ortulu != siyah)
    a.act("Panel(Tools)", 0.4)
    a.act("Tool(Quick(Jpeg)")
    a.bitsin()
    j = [x for x in ls(D) if x.endswith(".jpg")]
    ok("hızlı dönüştürmede de yok", j and model not in open(f"{D}\\{j[0]}", "rb").read(), j)
    ok("özgün dosya aynı", oz(p) == fotolar_oz)
    a.key("M", 0.6)
    a.act("Ed(Add)")
    a.iste_kapat()
    ok("kaydedilmemiş düzenleme çıkarken söylenir", not a.kapandi(1.5) and "kaydedilmedi" in a.ileti())
    a.kapat()
    [os.remove(f"{D}\\{x}") for x in j]
    a = App(p, BETTER_SEC=H)
    a.sec(1)
    a.act("Menu(Batch)")
    a.act("Ed(ForBatch(2))")
    a.act("Batch(Png, 0)")
    a.bitsin()
    b = open(f"{H}\\f01.png", "rb").read() if ls(H) == ["f01.png"] else b""
    ok("toplu işte hazır ayar", b == siyah, [len(b), len(siyah), len(duz), b[:300], siyah[:300]])
    a.kapat()


def png_oku(b):
    """RGB, RGBA ya da paletli PNG'yi satırlara açar: (en, boy, kanal, satırlar)."""
    w, h, derin, tur = struct.unpack(">IIBB", b[16:26])
    n, i, veri, palet = {2: 3, 3: 1, 6: 4}[tur], 8, b"", b""
    while i < len(b):
        m = struct.unpack(">I", b[i:i + 4])[0]
        if b[i + 4:i + 8] == b"IDAT":
            veri += b[i + 8:i + 8 + m]
        if b[i + 4:i + 8] == b"PLTE":
            palet = b[i + 8:i + 8 + m]
        i += m + 12
    en = (w * n * derin + 7) // 8
    veri, ust, v = zlib.decompress(veri), bytearray(en), []
    for y in range(h):
        f, s = veri[y * (en + 1)], bytearray(veri[y * (en + 1) + 1:(y + 1) * (en + 1)])
        if f:
            for x in range(en):
                sol, u_, c = s[x - n] if x >= n else 0, ust[x], ust[x - n] if x >= n else 0
                if f == 4:
                    p = sol + u_ - c
                    q = min((abs(p - sol), 0, sol), (abs(p - u_), 1, u_), (abs(p - c), 2, c))[2]
                else:
                    q = (0, sol, u_, (sol + u_) // 2)[f]
                s[x] = (s[x] + q) & 255
        ust = s
        if palet:
            maske = (1 << derin) - 1
            s = b"".join(palet[k * 3:k * 3 + 3] for x in range(w) for k in [s[x * derin // 8] >> 8 - derin - x * derin % 8 & maske])
        v.append(bytes(s))
    return w, h, 3 if palet else n, v


def cizim():
    """Fırça, basınç, silgi, şekil, ayna ve katmanlar kopyaya işler; geri alınır; özgün dosya değişmez."""
    p = f"{D}\\f01.png"
    png(p, 600, 400, (20, 20, 20))
    png(f"{D}\\f02.png", 600, 400)
    ilk = oz(p)
    a = App(p, BETTER_HEDEF=f"{H}\\k.png")

    def kopya():
        a.act("Export")
        a.bitsin()
        v = [f"{H}\\{x}" for x in ls(H)]
        r = open(v[0], "rb").read()
        assert len(v) == 1 and r.endswith(b"IEND\xaeB\x60\x82"), (v, len(r), r[:8], r[-20:])
        [os.remove(x) for x in v]
        return png_oku(r)

    def kirmizi(k, x0=0, x1=9999):
        w, h, n, v = k
        return [(x, y) for y in range(h) for x in range(x0, min(x1, w)) if v[y][x * n] > 220 and v[y][x * n + 1] < 110 and v[y][x * n + 2] < 100]

    a.key("E", 0.6)
    a.act("ExFmt(Png)")
    a.key("D", 0.6)
    a.act("Dr(Nib(Pen))")
    a.surukle((300, 300), (700, 300))
    ok("çizgi eklendi", a.cmd("cizgi") == 1, a.cmd("cizgi"))
    tek = kopya()
    k = kirmizi(tek)
    xs, ys = [q[0] for q in k], [q[1] for q in k]
    ok("çizgi kopyada düz ve kesintisiz", k and len(set(xs)) == max(xs) - min(xs) + 1 > 200 and max(ys) - min(ys) < 14, (len(k), xs and (min(xs), max(xs)), ys and (min(ys), max(ys))))
    for _ in range(4):
        a.key(0xDD, 0.1)  # ] kalınlaştırır
    a.cmd("kalem 1.0")
    a.surukle((300, 400), (700, 400))
    a.cmd("kalem 0.1")
    a.surukle((300, 500), (700, 500))
    k = kirmizi(kopya(), 200, 201)
    ustler = sorted({q[1] for q in k})
    kalin = [len(list(g)) for g in __import__("functools").reduce(lambda v, y: (v[-1].append(y) if v and v[-1][-1] == y - 1 else v.append([y])) or v, ustler, [])]
    ok("basınç kalınlığı değiştirir", len(kalin) == 3 and kalin[1] > kalin[2] * 2, kalin)
    a.cmd("kalem 0.6 s")
    a.surukle((500, 250), (500, 550))
    a.cmd("kalem -")
    ok("kalemin arkasındaki silgi", a.cmd("cizgi") == 4 and len(kirmizi(kopya())) > 0)
    for _ in range(3):
        a.act("Ed(Undo)", 0.2)
    ok("üç geri alma ilk çizgiye döner", a.cmd("cizgi") == 1 and kopya()[3] == tek[3])
    a.act("Ed(Redo)", 0.2)
    a.act("Ed(Undo)", 0.2)
    a.act("Dr(LayerAdd)")
    a.act("Dr(Nib(Erase))")
    a.surukle((500, 250), (500, 350))
    ok("silgi alttaki katmana dokunmaz", kopya()[3] == tek[3])
    a.act("Dr(LayerHide(1))")
    ok("gizli katman kopyaya çıkmaz", not kirmizi(kopya()))
    a.act("Dr(LayerSel(1))")
    a.surukle((300, 450), (600, 450))
    ok("gizli katmana çizilmez, söylenir", a.cmd("cizgi") == 2 and "gizli" in a.ileti(), a.ileti())
    a.act("ResetEdit")
    a.act("Dr(Nib(Pen))")
    a.act("Dr(Mirror)")
    a.surukle((300, 300), (380, 380))
    a.act("Dr(Mirror)")
    k = kirmizi(kopya())
    ok("aynalı çizim iki yanda eşit", a.cmd("cizgi") == 2 and k and abs(sum(q[0] < 300 for q in k) - sum(q[0] >= 300 for q in k)) < len(k) * 0.05, len(k))
    a.act("ResetEdit")
    a.act("Dr(Form(Oval))")
    a.act("Dr(Add)")
    k = kirmizi(kopya())
    orta = [(min(q[i] for q in k) + max(q[i] for q in k)) / 2 for i in (0, 1)] if k else []
    ok("klavyeyle elips ortaya konur", k and abs(orta[0] - 299.5) < 2 and abs(orta[1] - 199.5) < 2, orta)
    a.act("Rot(1)")
    w, h, n, v = don = kopya()
    ok("döndürülen fotoğrafta çizim de döner", (w, h) == (400, 600) and abs(len(kirmizi(don)) - len(k)) < len(k) * 0.03, (w, h, len(kirmizi(don)), len(k)))
    for _ in range(3):
        a.act("Rot(1)")
    a.act("Dr(Form(Free))")
    a.key(RIGHT, 0.8)
    ok("öbür fotoğrafta çizim yok", a.cmd("cizgi") == 0)
    a.key(0x25, 0.8)
    ok("dönünce çizim duruyor", a.cmd("cizgi") == 1)
    a.surukle((300, 300), (700, 300))
    a.iste_kapat()
    ok("kaydedilmemiş çizim çıkarken söylenir", not a.kapandi(1.5) and "kaydedilmedi" in a.ileti())
    ok("özgün dosya aynı", oz(p) == ilk)
    a.kapat()


def kitaplik():
    """Zaman çizelgesi çekim tarihine göre dizer; arama, albüm ve etiketler çalışır; taşınan, silinen dosyayı izler, geri alınır."""
    F = f"{D}\\foto"
    os.makedirs(F)

    def foto(ad, tarih, makine):
        m, t = makine.encode() + b"\0", tarih.encode() + b"\0"
        e = b"II*\0\x08\0\0\0" + struct.pack("<HHHII", 2, 0x110, 2, len(m), 38) + struct.pack("<HHII", 0x8769, 4, 1, 38 + len(m)) + b"\0\0\0\0" + m
        e += struct.pack("<HHHII", 1, 0x9003, 2, len(t), len(e) + 18) + b"\0\0\0\0" + t
        png(f"{F}\\{ad}", 300, 200, (len(m) * 9, 90, 160), e)

    foto("a.png", "2021:07:15 08:00:00", "Canon R5")
    foto("b.png", "2024:03:02 10:00:00", "Nikon Z6")
    foto("c.png", "2024:03:02 09:00:00", "Canon R5")
    foto("d.png", "2023:12:31 23:59:00", "Pixel 8")
    oz1 = [oz(f"{F}\\{x}") for x in ls(F)]
    a = App(ARA="1", **{"KITAP": F})
    a.act("HomeTab(2)", 0.6)
    a.act("Card(1, 0)", 0.8)
    ok("çekim tarihine göre dizili", bekle(lambda: a.gorunen() == ["b.png", "c.png", "d.png", "a.png"], 5), a.gorunen())
    a.act("Group(1)", 0.4)
    ok("ay seçilince o ay", a.gorunen() == ["b.png", "c.png"], a.gorunen())
    a.act("Group(0)", 0.4)
    a.act("Menu(Filter)", 0.4)
    a.act('Al(Filter("kamera:\\"Canon R5', 0.4)
    ok("makine süzgeci", a.gorunen() == ["c.png", "a.png"], a.gorunen())
    a.text(" tarih:2021")
    ok("tarihle birlikte", a.gorunen() == ["a.png"], a.gorunen())
    a.key(0x1B)
    a.key(HOME)
    a.act("Al(Section(19784", 0.3)  # 2 Mart 2024
    a.act("Menu(Album)", 0.4)
    a.act("Al(New)", 0.4)
    a.text("Yaz")
    a.key(ENTER, 0.6)
    a.act("Al(Tags)", 0.4)
    a.text("aile, deniz")
    a.key(ENTER, 0.6)
    raf = lambda: sorted(x for x in open(f"{D}\\ayar\\Better\\etiketler.tsv", encoding="utf-8").read().splitlines())
    ok("albüm ve etiketler kaydedildi", len(raf()) == 6, raf())
    a.key(0x1B)
    a.text("etiket:deniz")
    ok("etiketle arama", a.gorunen() == ["b.png", "c.png"], a.gorunen())
    a.key(0x1B)
    a.key(0x1B, 0.8)
    a.act("Card(1, 1)", 0.6)
    ok("albüm açıldı", a.gorunen() == ["b.png", "c.png"], a.gorunen())
    a.key(HOME)
    a.key(F2, 0.4)
    a.text("yeni")
    a.key(ENTER, 0.8)
    ok("adı değişen dosya albümde kaldı", sum("yeni.png" in x for x in raf()) == 3 and "yeni.png" in a.gorunen(), raf())
    a.key(INSERT)
    a.key(DELETE, 0.8)
    ok("silinen dosya albümden çıktı", len(raf()) == 3 and a.gorunen() == ["c.png"], raf())
    a.act("Undo", 1)
    ok("geri alınca döndü", len(raf()) == 6 and sorted(a.gorunen()) == ["c.png", "yeni.png"], [raf(), a.gorunen()])
    a.act("Menu(Shelf)", 0.4)
    a.act("Al(Drop)", 0.8)
    ok("albüm silindi, dosyalar duruyor", len(raf()) == 4 and len(ls(F)) == 4, raf())
    a.act("Undo", 0.6)
    ok("albüm geri geldi", len(raf()) == 6, raf())
    ok("fotoğraflar değişmedi", sorted(oz(f"{F}\\{x}") for x in ls(F)) == sorted(oz1))
    a.kapat()


def resim(p, tohum, w=240, h=160, bulanik=0):
    """Tohumla değişen renkli daireler; `bulanik` piksel yarıçapında yumuşatılır."""
    import random

    g = random.Random(tohum)
    d = [(g.random() * w, g.random() * h, (g.random() * 0.25 + 0.1) * h, [g.randrange(256) for _ in "rgb"]) for _ in range(6)]
    zemin = [g.randrange(60, 200) for _ in "rgb"]
    s = []
    for y in range(h):
        for x in range(w):
            c = zemin
            for a, b, r, k in d:
                if (x - a) ** 2 + (y - b) ** 2 < r * r:
                    c = k
            s.append(c)
    for _ in range(2 if bulanik else 0):  # önce yatay, sonra dikey ortalama
        t = [[sum(s[y * w + min(max(x + i, 0), w - 1)][k] for i in range(-bulanik, bulanik + 1)) // (2 * bulanik + 1) for k in range(3)] for y in range(h) for x in range(w)]
        s = [[sum(t[min(max(y + i, 0), h - 1) * w + x][k] for i in range(-bulanik, bulanik + 1)) // (2 * bulanik + 1) for k in range(3)] for y in range(h) for x in range(w)]
    par = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    ham = b"".join(b"\0" + bytes(v for c in s[y * w : (y + 1) * w] for v in c) for y in range(h))
    with open(p, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + par(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + par(b"IDAT", zlib.compress(ham, 1)) + par(b"IEND", b""))


def benzer():
    """Aynı ve benzer fotoğraflar gruplanır, iyisi nedeniyle önerilir; Better hiçbirini kendiliğinden seçmez ya da silmez."""
    resim(f"{D}\\net.png", 1)
    resim(f"{D}\\bulanik.png", 1, bulanik=2)
    resim(f"{D}\\es.png", 2)
    shutil.copy2(f"{D}\\es.png", f"{D}\\es (1).png")
    for i in (3, 4, 5):
        resim(f"{D}\\tek{i}.png", i)
    oz1 = {x: oz(f"{D}\\{x}") for x in ls(D)}
    a = App(f"{D}\\net.png")
    a.key("G", 0.8)
    a.act("Al(Alike)")
    a.bitsin()
    ok("iki grup, ilgisizler yok", bekle(lambda: sorted(a.gorunen()) == ["bulanik.png", "es (1).png", "es.png", "net.png"], 3), a.gorunen())
    ok("kendiliğinden seçim yok", "Unpick" not in a.dok() and {x: oz(f"{D}\\{x}") for x in ls(D)} == oz1)
    a.act("Al(Side(1", 0.8)
    d = a.dok()
    ok("yan yana açıldı", "View" in d[:12], d[:80])
    a.key(0x09)
    a.key(DELETE, 1)
    ok("silinen dosya çöp kutusuna gitti, ötekiler duruyor", len(ls(D)) == len(oz1) - 1, ls(D))
    a.act("Undo", 1)
    ok("geri geldi", {x: oz(f"{D}\\{x}") for x in ls(D)} == oz1, ls(D))
    a.kapat()
    a = App(f"{D}\\net.png")
    a.sec(4)
    a.act("Compare", 1)
    a.act("Menu(More)", 0.4) if "Menu(More)" in a.dok() else None
    ok("dörtlü karşılaştırma", a.cmd("goz") == 4, a.cmd("goz"))
    for _ in range(3):
        a.key(0x09, 0.2)
    a.key(RIGHT, 0.6)
    ok("etkin gözün fotoğrafı değişti", a.cmd("goz") == 4)
    a.key(0x4B, 0.5)
    ok("karşılaştırma kapandı", a.cmd("goz") == 1)
    a.kapat()


def toplu():
    """Toplu iş her sayfayı çevirir, bozuk dosyayı bildirir."""
    fotolar(2)
    tiff(f"{D}\\g.tif", 3)
    open(f"{D}\\h.png", "wb").write(b"\x89PNG\r\n\x1a\nbozuk")
    a = App(f"{D}\\f01.png", BETTER_SEC=H)
    a.sec(4)
    a.act("Menu(Batch)")
    a.act("Batch(Webp")
    a.bitsin()
    alt = [f"{x}/{y}" for x in os.listdir(H) if os.path.isdir(f"{H}\\{x}") for y in ls(f"{H}\\{x}")]
    ok("fotoğraflar çevrildi", ls(H) == ["f01.webp", "f02.webp"], ls(H))
    ok("üç sayfanın üçü de çevrildi", alt == [f"g-sayfalar/sayfa-00{i}.webp" for i in (1, 2, 3)], alt)
    a.kapat()


def esler():
    """RAW eşi ve düzenleme kayıtları taşıma, adlandırma ve geri almada fotoğrafla birlikte kalır."""
    fotolar(1)
    for x in ("IMG.jpg", "IMG.cr2", "IMG.xmp", "IMG.aae"):
        shutil.copy(f"{D}\\f01.png", f"{D}\\{x}")
    once = ls(D)
    a = App(f"{D}\\IMG.jpg", BETTER_SEC=H)
    a.key(0x76, 0.5)
    a.act("SendTo(true, None)")
    a.bitsin()
    ok("birlikte taşındı", ls(H) == ["IMG.aae", "IMG.cr2", "IMG.jpg", "IMG.xmp"], ls(H))
    a.act("Undo")
    a.bitsin()
    ok("birlikte geri geldi", ls(D) == once and not ls(H), (ls(D), ls(H)))
    a.kapat()
    a = App(f"{D}\\IMG.jpg")
    a.key(F2, 0.5)
    a.text("Gezi")
    a.key(ENTER, 0.8)
    ok("birlikte adlandırıldı", ls(D) == ["Gezi.aae", "Gezi.cr2", "Gezi.jpg", "Gezi.xmp", "f01.png"], ls(D))
    a.kapat()


def sil():
    """Çok dosya silinirken pencere donmaz; hepsi geri gelir."""
    fotolar(150, w=60, h=40)
    a = App(f"{D}\\f01.png")
    a.sec(120, 0.04)
    t = time.time()
    a.act("Delete", 0)
    t = time.time() - t
    a.bitsin()
    ok("120 dosya gitti", len(ls(D)) == 30, len(ls(D)))
    ok("pencere beklemedi", t < 0.3, f"{t:.2f} sn")
    a.act("Undo")
    a.bitsin()
    ok("hepsi geri geldi", len(ls(D)) == 150, len(ls(D)))
    a.kapat()


def liste():
    """Birlikte açılan yüzlerce dosya pencereyi bekletmez."""
    fotolar(1, w=60, h=40)
    v = [f"{D}\\{i:03}.png" for i in range(250)]
    for x in v:
        shutil.copy(f"{D}\\f01.png", x)
    a = App(f"{D}\\f01.png")
    en = time.time()
    a.cmd("birak " + "|".join(v))
    en = time.time() - en
    ok("bırakma beklemedi", en < 0.1, f"{en:.2f} sn")
    son = time.time() + 6
    while time.time() < son:
        t = time.time()
        a.cmd("jobs")
        en = max(en, time.time() - t)
        time.sleep(0.02)
    ok("en uzun bekleme kısa", en < 0.3, f"{en:.2f} sn")
    a.key(0x23, 1)  # End
    ok("listenin hepsi açıldı", a.cmd("act Goto(248)") == 1)
    a.kapat()


def kapanis():
    """Dışa aktarma sürerken kapatmak sorar; hiçbir seçenek yarım dosya bırakmaz."""
    fotolar(8, w=7200, h=4800)
    h = {x: oz(f"{D}\\{x}") for x in ls(D)}

    def basla():
        a = App(f"{D}\\f01.png", BETTER_SEC=H)
        a.sec(8)
        a.act("Menu(Batch)")
        a.act("Batch(Webp", 0.3)
        a.iste_kapat()
        time.sleep(0.2)
        return a

    a = basla()
    ok("iş sürerken pencere açık kaldı", bool(pencereler().get(a.pid)) and a.cmd("jobs") == 1)
    a.act("CloseHow(2)", 0)
    ok("durdurup kapandı", a.kapandi())
    n = len(ls(H))
    ok("yarım dosya yok", n < 8 and not artik(), (n, artik()))
    ok("çıkanlar sağlam", all(open(f"{H}\\{x}", "rb").read(4) == b"RIFF" for x in ls(H)))
    for x in ls(H):
        os.remove(f"{H}\\{x}")
    a = basla()
    a.act("CloseHow(1)", 0)
    ok("işi bitirip kapandı", a.kapandi(90) and len(ls(H)) == 8 and not artik(), (ls(H), artik()))
    ok("özgün dosyalar aynı", {x: oz(f"{D}\\{x}") for x in ls(D)} == h)


def ekran():
    """Büyük ekrana taşınan pencerede ön izleme yeniden hazırlanır, küçük ekranda gereksiz yere çözülmez."""
    fotolar(3, w=5000, h=3000)
    a = App(f"{D}\\f02.png")
    a.cmd("mon 1280 720")
    a.key(RIGHT, 1.0)
    ilk = a.cmd("boy")
    a.cmd("mon 3840 2160")
    buyuk = bekle(lambda: (a.cmd("boy") > 3000) and a.cmd("boy"))
    a.cmd("mon 1280 720")
    a.key(0x25, 0.6)
    ok("4K ekranda net", buyuk and buyuk > 3000, (ilk, buyuk))
    ok("ekran değişiminden sonra çalışıyor", a.cmd("boy") > 0)
    a.kapat()


def aygit():
    """Ekran kartı kaybolunca program aynı dosyayla geri gelir; süren iş yarım dosya bırakmaz, sonsuz döngü olmaz."""
    fotolar(8, w=7200, h=4800)
    a = App(f"{D}\\f03.png", BETTER_SEC=H)
    a.sec(8)
    a.act("Menu(Batch)")
    a.act("Batch(Webp", 0.3)
    ok("iş sürüyor", a.cmd("jobs") == 1)
    sayi = 0
    while sayi < 6:
        eski = set(pencereler())
        a.cmd("kayip")
        ok("eski pencere kapandı", a.kapandi(12))
        if not sayi:
            ok("yarım dosya yok", not artik(), artik())
        yeni = bekle(lambda: {p: h for p, h in pencereler().items() if p not in eski}, 4)
        if not yeni:
            break
        sayi += 1
        pid, h = yeni.popitem()
        a = App(h=h, pid=pid)
        time.sleep(1)
    else:
        a.kapat()
    ok("üç kez geri geldi, dördüncüde durdu", sayi == 3, sayi)


def puan():
    """Puan dosyası okunamazken ad ya da yer değişirse bildirilir; okunabiliyorsa puan dosyayla gider."""
    fotolar(2)
    p = f"{D}\\ayar\\Better\\puanlar.tsv"
    os.makedirs(os.path.dirname(p))
    oku = lambda: sorted(s.split("\\")[-1] for s in open(p, encoding="utf-8").read().splitlines())
    with open(p, "w", encoding="utf-8") as f:
        f.write(f"{D}\\f01.png\t5\n{D}\\f02.png\t3\n")

    def adla(a, ad):
        a.key(F2, 0.5)
        a.text(ad)
        a.key(ENTER, 1.5)

    a = App(f"{D}\\f01.png", BETTER_SEC=H)
    with Kilit(p):
        adla(a, "bir")
        m = a.ileti()
    ok("adlandırmada bildirildi", "puan" in m.lower() and "bir.png" in ls(D), m)
    a.act("Undo", 1)
    with Kilit(p):
        a.key(0x76, 0.5)
        a.act("SendTo(true, None)")
        a.bitsin()
        time.sleep(0.6)
        m = a.ileti()
    ok("taşımada bildirildi", "puan" in m.lower() and ls(H) == ["f01.png"], m)
    a.kapat()
    # Dosya açılışta okunamadıysa puanlar bellekte yoktur; yine de kaybolmamalı ya da susulmamalı.
    with Kilit(p):
        a = App(f"{D}\\f02.png")
    adla(a, "iki")
    ok("açılışta okunamayan puan da dosyayla gitti", "iki.png\t3" in oku(), oku())
    a.kapat()


def ayar():
    """Yazılamayan ayarlar kapanırken bildirilir; ikinci kapatma yine de kapatır."""
    fotolar(1)
    a = App(f"{D}\\f01.png")
    a.kapat()  # ayar dosyası oluşsun
    p = f"{D}\\ayar\\Better\\ayarlar.ini"

    def degis():
        a = App(f"{D}\\f01.png")
        a.key("E", 0.5)
        a.act("ExMeta(false)")
        return a

    a = degis()
    with Kilit(p):
        a.iste_kapat()
        ok("pencere açık kaldı", not a.kapandi(2.5))
        m = a.ileti() if not a.kapandi(0) else ""
        ok("nedeni söylendi", "ayar" in m.lower(), m)
    a.kapat()
    ok("dosya açılınca kaydedildi", "cekim_bilgisi=0" in open(p, encoding="utf-8").read())
    with open(p, encoding="utf-8") as f:
        once = f.read().replace("cekim_bilgisi=0", "cekim_bilgisi=1")
    with open(p, "w", encoding="utf-8") as f:
        f.write(once)
    a = degis()
    with Kilit(p):
        a.iste_kapat()
        a.kapandi(2)
        a.iste_kapat()
        ok("ikinci istekte kapandı", a.kapandi(8))
    ok("ayar dosyası bozulmadı", open(p, encoding="utf-8").read() == once)


def harf():
    """Aynı klasör başka harf büyüklüğüyle ya da başka yoldan seçilirse fotoğraf yeni ad almaz."""
    fotolar(1)
    a = App(f"{D}\\f01.png", BETTER_SEC=D.swapcase())
    a.key(0x76, 0.5)
    a.act("SendTo(true, None)")
    a.bitsin()
    ok("ad değişmedi", ls(D) == ["f01.png"], ls(D))
    a.kapat()


def kare():
    """Yazılamayan ya da yarıda kalan video karesi boş dosya bırakmaz."""
    y4m(f"{D}\\v.y4m", 1, 3840, 2160)
    kareler = lambda: {x: os.path.getsize(f"{D}\\{x}") for x in ls(D) if x.endswith(".png")}
    a = App(f"{D}\\v.y4m")
    a.key("P", 1)
    ok("kare kaydedildi", [n > 100 for n in kareler().values()] == [True], kareler())
    a.kapat()
    for _ in range(3):
        a = App(f"{D}\\v.y4m")
        a.key("P", 0)
        a.kapat()
    ok("hemen kapatınca boş kare yok", 0 not in kareler().values(), kareler())
    a = App(f"{D}\\v.y4m", ARA="0")
    a.key("P", 0)
    m = a.ileti()
    time.sleep(1.5)
    ok("oynatıcı hazır değilken boş kare yok", 0 not in kareler().values(), (kareler(), m))
    eski = set(pencereler())
    a.key("P", 0)
    a.cmd("kayip")
    a.kapandi(12)
    ok("program yeniden açılırken boş kare yok", 0 not in kareler().values(), kareler())
    bekle(lambda: set(pencereler()) - eski, 4)


def oynat():
    """libmpv program klasöründen yüklenir, video ve müzik gerçekten ilerler. Dağıtılan exe'yle de çalışır."""
    y4m(f"{D}\\v.y4m")
    wav(f"{D}\\m.wav")
    v = [f"{D}\\v.y4m", f"{D}\\m.wav"] + [os.path.abspath(x) for x in os.environ.get("ORNEK", "").split("|") if x]
    for x in v:
        a = App(x)
        time.sleep(3)
        m = [y for y in a.moduller() if "mpv" in y.lower()]
        ok(f"{os.path.basename(x)}: libmpv doğru yerden", [y.lower() for y in m] == [os.path.join(os.path.dirname(EXE), "libmpv-2.dll").lower()], m)
        a.kapat()
        g = {s.split("\t")[0]: s.split("\t")[1:3] for s in open(f"{D}\\ayar\\Better\\gecmis.tsv", encoding="utf-8").read().splitlines()}.get(x, ["0", "0"])
        ok(f"{os.path.basename(x)}: ilerledi ({g[0]} / {g[1]} sn)", float(g[0]) > 1 and float(g[1]) > 1, g)


def geride():
    """Taşıma sürerken kapanılırsa taşınmış dosyaların puanı ve izleme geçmişi yeni yerlerine geçer."""
    kayit = f"{D}\\ayar\\Better"
    os.makedirs(kayit)

    def dene(ad, kapat):
        for x in ls(H):
            os.remove(f"{H}\\{x}")
        fotolar(12, w=60, h=40)
        with open(f"{kayit}\\puanlar.tsv", "w", encoding="utf-8") as f:
            f.writelines(f"{D}\\{x}\t4\n" for x in ls(D))
        with open(f"{kayit}\\gecmis.tsv", "w", encoding="utf-8") as f:
            f.writelines(f"{D}\\{x}\t30.0\t600.0\t1\t{x}\n" for x in ls(D))
        a = App(f"{D}\\f01.png", BETTER_SEC=H, BETTER_YAVAS="150")  # 12 dosya yaklaşık 2 saniye
        a.sec(12, 0.05)
        a.key(0x76, 0.5)
        a.act("SendTo(true, None)", 0.7)
        ok(f"{ad}: iş sürüyor", a.cmd("jobs") == 1)
        kapat(a)
        oku = lambda n: sorted(s.split("\t")[0] for s in open(f"{kayit}\\{n}", encoding="utf-8").read().splitlines())
        yer = sorted([f"{D}\\{x}" for x in ls(D)] + [f"{H}\\{x}" for x in ls(H)])
        n = len(ls(H))
        ok(f"{ad}: dosyalar tam", n > 0 and len(yer) == 12 and not artik(), (n, len(yer), artik()))
        ok(f"{ad}: puanlar dosyalarla", oku("puanlar.tsv") == yer, set(oku("puanlar.tsv")) ^ set(yer))
        ok(f"{ad}: geçmiş dosyalarla", oku("gecmis.tsv") == yer, set(oku("gecmis.tsv")) ^ set(yer))
        return a

    def durdur_kapat(a):
        a.iste_kapat()
        time.sleep(0.2)
        a.act("CloseHow(2)", 0)
        ok("kapandı", a.kapandi())

    def aygit_kaybi(a):
        eski = set(pencereler())
        a.cmd("kayip")
        ok("eski pencere kapandı", a.kapandi(12))
        yeni = bekle(lambda: {p: h for p, h in pencereler().items() if p not in eski}, 4)
        ok("yeniden açıldı", bool(yeni))
        for p, h in (yeni or {}).items():
            time.sleep(1)
            App(h=h, pid=p).kapat()

    def oturum_sonu(a):
        r = C.c_ssize_t()
        u.SendMessageTimeoutW(a.h, 0x16, 1, None, 0, 9000, C.byref(r))

    def yalniz_durdur(a):
        a.act("JobStop", 0.6)
        ok("dosyalar arasında durdu", a.cmd("jobs") == 0 and 0 < len(ls(H)) < 12, len(ls(H)))
        ok("kaç dosyanın bittiği söylendi", "durduruldu" in a.ileti() and f"{len(ls(H))}/12" in a.ileti(), a.ileti())

    a = dene("durdur", yalniz_durdur)
    a.act("Undo", 1.5)
    ok("durdurulan taşıma geri alınır", len(ls(H)) == 0 and len([x for x in ls(D) if x.endswith(".png")]) == 12, (len(ls(H)), len(ls(D))))
    a.kapat()
    dene("durdur ve kapat", durdur_kapat)
    dene("aygıt kaybı", aygit_kaybi)
    durdur(dene("Windows kapanıyor", oturum_sonu).pid)


def belge():
    """Çok sayfalı belgede her sayfanın çizimi ve örtülen yeri bütün sayfaların kopyasına işler."""
    p = f"{D}\\belge.pdf"
    shutil.copy(os.path.join(os.path.dirname(os.path.abspath(__file__)), "ornek", "belge.pdf"), p)
    ilk = oz(p)
    a = App(p)

    def kirmizi(yol):
        w, h, n, v = png_oku(open(yol, "rb").read())
        return sum(1 for y in range(0, h, 4) for x in range(0, w, 4) if v[y][x * n] > 220 and v[y][x * n + 1] < 110 and v[y][x * n + 2] < 100) / (w * h / 16)

    def sayfalar():
        a.key("T", 0.5)
        a.act("Tool(PagesAll)")
        a.bitsin()
        a.key("T", 0.3)
        d = [x for x in os.listdir(D) if x.startswith("belge-")]
        assert len(d) == 1, (d, a.ileti())
        k = [kirmizi(f"{D}\\{d[0]}\\{x}") for x in sorted(os.listdir(f"{D}\\{d[0]}"))[:4]]
        shutil.rmtree(f"{D}\\{d[0]}")
        return k

    bos = sayfalar()
    a.act("Tool(PageSet(1))", 0.8)
    a.key("M", 0.5)
    a.act("Ed(Shape(Solid))")
    a.surukle((420, 300), (600, 450))
    a.act("Tool(PageSet(0))", 0.8)
    a.key("D", 0.5)
    a.surukle((420, 350), (600, 350))
    ok("belge sayfasına çizilir", a.cmd("cizgi") == 1)
    k = sayfalar()
    ok("açık sayfanın çizimi kopyada", k[0] > bos[0] + 0.0005, (bos, k))
    ok("başka sayfada örtülen yer kopyada da örtülü", k[1] > bos[1] + 0.02, (bos, k))
    ok("öbür sayfalar değişmez", k[2:] == bos[2:], (bos, k))
    a.key("D", 0.5)
    a.act("Dr(LayerHide(1))")
    a.act("Tool(PageSet(1))", 0.8)
    a.act("ResetEdit")
    a.iste_kapat()
    ok("gizli katmandaki çizim de çıkarken söylenir", not a.kapandi(1.5) and "kaydedilmedi" in a.ileti(), a.ileti())
    ok("özgün belge aynı", oz(p) == ilk)
    a.kapat()


HEPSI = [secim, kaydet, cekim, duzenle, toplu, esler, sil, liste, kapanis, ekran, aygit, puan, ayar, harf, kare, oynat, geride, kitaplik, benzer, cizim, belge]
if yok := set(sys.argv[2:]) - {t.__name__ for t in HEPSI}:
    sys.exit(f"böyle bir akış yok: {', '.join(yok)}")
if IS > 1:
    adlar, kok = [t.__name__ for t in HEPSI if not sys.argv[2:] or t.__name__ in sys.argv[2:]], tempfile.mkdtemp(prefix="better-kosu-")
    isler = []
    for i in range(min(IS, len(adlar))):
        os.mkdir(d := f"{kok}\\{i}")
        for x in ("Better.exe", "libmpv-2.dll"):
            shutil.copy2(f"{os.path.dirname(EXE)}\\{x}", d)
        e = dict(os.environ, BETTER_KAYIT=f"Software\\BetterTest\\{i}", PYTHONIOENCODING="utf-8")
        isler.append(subprocess.Popen([sys.executable, __file__, f"{d}\\Better.exe", *adlar[i::IS]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=e))
    son = [(p.communicate()[0].decode("utf-8", "replace"), p.returncode) for p in isler]
    print("\n".join(s.rstrip() for s, _ in son))
    shutil.rmtree(kok, ignore_errors=True)
    hata = sum(bool(c) for _, c in son)
    print("BÜTÜN KOŞULAR TAMAM" if not hata else f"{hata} koşuda hata var")
    sys.exit(bool(hata))
for t in HEPSI:
    if sys.argv[2:] and t.__name__ not in sys.argv[2:]:
        continue
    print(t.__name__, "-", t.__doc__.splitlines()[0], flush=True)
    D = tempfile.mkdtemp(prefix="better-pencere-")
    H = f"{D}\\hedef"
    os.mkdir(H)
    try:
        t()
    except AssertionError as e:
        ok(t.__name__, False, e)
    finally:
        for p in set(pencereler()) - ONCEKI:
            durdur(p)
        time.sleep(0.3)
        shutil.rmtree(D, ignore_errors=True)
print("hepsi tamam" if not hata else f"{hata} hata")
sys.exit(bool(hata))
