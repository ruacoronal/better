"""İlk ve sonraki görüntü hızı. Pencere gizli açılır, kullanıcının ayar ve geçmişine dokunulmaz.

Kullanım: python testler/hiz.py Better.exe resim.jpg [eski/Better.exe] [tur sayısı]
İki program verilirse sırayla ölçülür; böylece bilgisayarın yükü ikisini de aynı etkiler.
"""
import ctypes as C, ctypes.wintypes as W, os, re, shutil, statistics as st, subprocess, sys, tempfile, time

u = C.windll.user32
u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]


def pencere(pid):
    bulunan = []

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def bak(h, _):
        p, ad = W.DWORD(), C.create_unicode_buffer(40)
        u.GetWindowThreadProcessId(h, C.byref(p))
        u.GetClassNameW(h, ad, 40)
        if p.value == pid and ad.value == "BetterPencere":
            bulunan.append(h)
        return True

    u.EnumWindows(bak, 0)
    return bulunan[0] if bulunan else None


def olc(exe, resim, ortam, tus):
    p = subprocess.Popen([exe, resim], env=ortam, stderr=subprocess.PIPE)
    try:
        son = time.time() + 10
        while not (h := pencere(p.pid)) and time.time() < son:
            time.sleep(0.02)
        if not h:
            raise SystemExit(f"{exe}: pencere açılmadı")
        time.sleep(1.5)
        for _ in range(tus):
            u.PostMessageW(h, 0x100, 0x27, 0)
            time.sleep(0.035)
        time.sleep(1.5)
        u.PostMessageW(h, 0x10, 0, 0)
        return p.communicate(timeout=10)[1].decode("utf-8", "replace")
    finally:
        if p.poll() is None:
            p.kill()


def main():
    a = sys.argv[1:]
    if len(a) < 2:
        raise SystemExit(__doc__)
    tur = int(a.pop()) if a[-1].isdigit() else 7
    exeler = [a[0]] + a[2:3]
    with tempfile.TemporaryDirectory() as d:
        uz = os.path.splitext(a[1])[1]
        os.mkdir(f"{d}/resim")
        for i in range(40):
            shutil.copy2(a[1], f"{d}/resim/{i:03}{uz}")
        ortam = dict(os.environ, BETTER_ARKADA="1", BETTER_OLCUM="1", BETTER_AYAR=f"{d}/ayar", BETTER_KITAPLIK=f"{d}/yok", BETTER_KAYIT="Software\\BetterTest")
        sonuc = {e: ([], []) for e in exeler}
        for _ in range(tur):
            for e, (ilk, sonra) in sonuc.items():
                t = olc(e, f"{d}/resim/000{uz}", ortam, 30)
                ilk.append(float(re.search(r"([\d.]+) ms  ilk içerik", t)[1]))
                sonra.append(float(re.findall(r"gezinme ([\d.]+)", t)[-1]))
        for e, (ilk, sonra) in sonuc.items():
            print(f"{e}\n  ilk görüntü {st.median(ilk):.0f} ms | tuş bırakılınca {st.median(sonra):.0f} ms (en kötü {max(sonra):.0f})")


main()
