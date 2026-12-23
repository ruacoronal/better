"""Öykünücüdeki uygulamayı adb ile sürer; bilgisayarın ekranına, faresine ve klavyesine dokunmaz."""
import subprocess, os, re, time, sys, xml.etree.ElementTree as ET
SERI = os.environ.get("SERI", "emulator-5584"); PKG = "io.github.ruacoronal.better"
ENV = {**os.environ, "MSYS_NO_PATHCONV": "1"}
def adb(*a, raw=False, ok=True):
    r = subprocess.run(["adb", "-s", SERI, *a], capture_output=True, env=ENV, timeout=60)
    if ok and r.returncode: raise RuntimeError((a, r.stdout[-400:], r.stderr[-400:]))
    return r.stdout if raw else r.stdout.decode("utf-8", "replace")
def sh(c, **k): return adb("shell", c, **k)
def shot(f): open(f, "wb").write(adb("exec-out", "screencap -p", raw=True))
def nodes():
    for _ in range(4):
        t = adb("exec-out", "uiautomator dump /dev/tty 2>/dev/null")
        i, j = t.find("<?xml"), t.rfind("</hierarchy>")
        if i >= 0 and j > 0:
            return [(n.get("text") or n.get("content-desc") or "", tuple(map(int, re.findall(r"-?\d+", n.get("bounds")))), n) for n in ET.fromstring(t[i:j + 12]).iter("node")]
        time.sleep(.3)
    raise RuntimeError("ekran okunamadı")
def texts(): return [t for t, _, _ in nodes() if t]
def find(t, part=False): return [(s, b) for s, b, _ in nodes() if (t in s if part else s == t)]
def wait(t, part=False, sec=8):
    e = time.time() + sec
    while time.time() < e:
        f = find(t, part)
        if f: return f
        time.sleep(.2)
    raise AssertionError(f"yok: {t!r}; ekranda: {texts()[:60]}")
def tap(t, part=False, n=0, sec=8):
    b = wait(t, part, sec)[n][1]; sh(f"input tap {(b[0] + b[2]) // 2} {(b[1] + b[3]) // 2}"); time.sleep(.45)
def back(): sh("input keyevent 4"); time.sleep(.45)
def gone(t, sec=6):
    e = time.time() + sec
    while time.time() < e:
        if not find(t): return
        time.sleep(.2)
    raise AssertionError(f"hâlâ ekranda: {t!r}")
def crash(): 
    p = sh("pidof " + PKG, ok=False).strip(); l = adb("logcat", "-d", "-b", "crash")
    return "" if PKG not in l else l[-3000:]
def start(clean=False, dil="tr-TR"):
    if clean: sh("pm clear " + PKG)
    sh("am force-stop " + PKG); adb("logcat", "-b", "all", "-c", ok=False)
    for p in ("READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO", "READ_MEDIA_VISUAL_USER_SELECTED", "ACCESS_MEDIA_LOCATION"): sh(f"pm grant {PKG} android.permission.{p}", ok=False)
    sh(f"cmd locale set-app-locales {PKG} --locales {dil}"); sh(f"am start -W -n {PKG}/.MainActivity")
_K = []
def kare(): _K.append(adb("exec-out", "screencap", raw=True))
def tabaka(f, k=2):
    """Alınan ekranları yan yana, `k` kat küçültüp tek PNG yazar."""
    import array, struct, zlib
    im = []
    for b in _K:
        w, h = struct.unpack("<II", b[:8]); a = array.array("I"); a.frombytes(b[len(b) - w * h * 4:]); im.append([a[y * w:(y + 1) * w:k].tobytes() + b"\x80\x80\x80\xff" * 6 for y in range(0, h, k)])
    H = max(map(len, im)); W = sum(len(i[0]) for i in im) // 4
    rows = b"".join(b"\0" + b"".join(i[y] if y < len(i) else b"\x80\x80\x80\xff" * (len(i[0]) // 4) for i in im) for y in range(H))
    c = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(f, "wb").write(b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)) + c(b"IDAT", zlib.compress(rows, 1)) + c(b"IEND", b"")); _K.clear()
