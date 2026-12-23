"""Better Android akış denemeleri: `python testler/akis.py [akış…]`. Önce uygulama kurulmuş, `ornek.py` çalışmış olmalı."""
import sys, os, time, struct, hashlib
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cihaz import *

def rows(uri="images", cols="_display_name:relative_path:_size", where=""):
    q = f"content query --uri content://media/external/{uri}/media --projection {cols}" + (f" --where \"{where}\"" if where else "")
    return [dict(p.split("=", 1) for p in l.split(" ", 2)[2].split(", ")) for l in sh(q).splitlines() if l.startswith("Row:")]
def names(**k): return sorted(r["_display_name"] for r in rows(**k))
def data(path): return adb("exec-out", f"cat '{path}'", raw=True)
def digest(path): return hashlib.sha256(data(path)).hexdigest()
def swipe(a, b, c, d, ms=250): sh(f"input swipe {a} {b} {c} {d} {ms}"); time.sleep(.5)
def screen():
    b = adb("exec-out", "screencap", raw=True); w, h = struct.unpack("<II", b[:8]); o = len(b) - w * h * 4
    return lambda x, y: tuple(b[o + (y * w + x) * 4:][:3])
def red(px, x, y): return any(p[0] > 200 and p[1] < 110 and p[2] < 110 for d in range(-14, 15) for p in [px(x + d, y)])
def allow(*words):
    """Android'in kendi onay penceresindeki olumlu düğme."""
    e = time.time() + 8
    while time.time() < e:
        for t, b, n in nodes():
            if n.get("package") != PKG and t.lower() in ("allow", "move to trash", "delete", "restore", "izin ver", *words) and n.get("clickable") == "true":
                sh(f"input tap {(b[0] + b[2]) // 2} {(b[1] + b[3]) // 2}"); time.sleep(1); return t
        time.sleep(.2)
    raise AssertionError(f"onay penceresi yok: {texts()}")
def ready(clean=False, **k): start(clean, **k); wait("Seç" if k.get("dil", "tr").startswith("tr") else "Select", sec=15); time.sleep(.8)
def photo(name):
    b = wait(name, True)[0][1]
    if (b[1] + b[3]) / 2 > 2000 and b[3] > 1200: swipe(540, 1700, 540, 1000, 600); time.sleep(.6)
    tap(name, True); wait("Bilgi"); time.sleep(.6)
def write(t): sh("input text '" + t.replace(" ", "%s") + "'"); time.sleep(.4)
def line_to(t, tries=6):
    for _ in range(tries):
        if find(t): return
        swipe(540, 1900, 540, 1200)
    raise AssertionError(f"yok: {t}: {texts()}")

def duzenle():
    ready(); f = "/sdcard/DCIM/Camera/IMG_0002.jpg"; old = digest(f); n = names()
    photo("IMG_0002.jpg"); tap("Düzenle"); wait("Çizim alanı" if find("Çizim alanı") else "Ayarla"); time.sleep(1)
    tap("Ayarla"); swipe(560, 1935, 760, 1935); kare(); tap("İşaretle"); swipe(200, 800, 800, 800); tap("Ok"); swipe(200, 1000, 800, 1000); tap("Kutu"); swipe(300, 660, 700, 740)
    px = screen(); time.sleep(.3)
    assert red(px, 500, 800) or any(red(px, 500, 800 + d) for d in range(-8, 9)), "kalem çizgisi kaybolmuş"
    assert any(red(px, 400, 1000 + d) for d in range(-8, 9)), "ok kaybolmuş"
    assert any(red(px, 300, 700 + d) for d in range(-8, 9)), "kutu kaybolmuş"
    tap("Geri al"); px = screen(); assert not any(red(px, 300, 700 + d) for d in range(-8, 9)), "geri alma kutuyu silmedi"
    tap("Yinele"); tap("Kopyayı kaydet"); wait("Yeni kopya", True, 15)
    new = [x for x in names() if x not in n]; assert len(new) == 1, new
    assert digest(f) == old, "özgün dosya değişti"
    b = data("/sdcard/DCIM/Camera/" + new[0]); assert b"iPhone 16" in b[:4096], "kopyada kamera bilgisi yok"

def cop():
    ready(); n = names(); photo("IMG_0003.jpg"); tap("Sil"); time.sleep(.8)
    if find("Vazgeç"): tap("Çöpe taşı" if find("Çöpe taşı") else "Sil", n=-1)
    print("  onay:", allow()); time.sleep(1)
    assert "IMG_0003.jpg" not in names(), "çöpe gitmedi"
    while not find("Araçlar"): back()
    tap("Araçlar"); tap("Çöp kutusu"); time.sleep(.8); kare()
    tap("IMG_0003.jpg", True); time.sleep(.8); print("  çöpte:", texts()[-6:]); tap("Geri yükle"); 
    try: print("  onay:", allow())
    except AssertionError as e: print("  onaysız")
    time.sleep(1); assert names() == n, "geri gelmedi"

def album():
    ready(); photo("IMG_0004.jpg"); tap("Albüm"); tap("Yeni albüm"); time.sleep(.6); write("Yaz tatili"); tap("Oluştur"); time.sleep(1)
    tap("Diğer"); tap("Etiketle ve puanla"); time.sleep(.6); print("  etiket sayfası:", texts()[:14]); tap("Etiket ekle"); write("deniz"); kare(); tap("Tamam"); time.sleep(.8)
    back(); tap("Albümler"); wait("Yaz tatili"); tap("Ara"); tap("Yer, tarih", True); write("deniz"); time.sleep(1.2); kare()
    assert find("IMG_0004.jpg", True) and not find("IMG_0002.jpg", True), texts()

def gizli():
    ready(); photo("anim.gif"); tap("Diğer"); tap("Gizle"); time.sleep(1.2)
    while not find("Araçlar"): back()
    time.sleep(.6); assert not find("anim.gif", True), "gizlenen hâlâ görünüyor"; assert "anim.gif" in names(), "gizlenen dosya yerinden oynamış"

def dosya():
    """Kopyalama, yeniden adlandırma ve dönüştürme; özgün dosyalar değişmez."""
    ready(); f = "/sdcard/DCIM/Camera/IMG_0000.jpg"; old = digest(f); photo("IMG_0000.jpg")
    tap("Diğer"); tap("Klasöre taşı ya da kopyala"); time.sleep(.8); print("  klasörler:", texts()[:14]); tap("Tatil"); time.sleep(.6); tap("Kopyala"); time.sleep(2.5)
    c = [x for x in rows() if x["_display_name"].startswith("IMG_0000") and "Tatil" in x["relative_path"]]; assert c, "kopya yok"
    assert digest("/sdcard/" + c[0]["relative_path"] + c[0]["_display_name"]) == old == digest(f), "kopya bayt bayt aynı değil"
    tap("Diğer"); tap("Boyutlandır ve dönüştür"); time.sleep(.8); kare(); print("  dönüştür:", texts()[:16]); n = names(); tap("Kopyaları kaydet"); time.sleep(4)
    new = [x for x in names() if x not in n]; assert len(new) == 1, new; assert digest(f) == old; print("  çıktı:", new)

def paylas():
    """Bilgisiz paylaşımda dosyanın içinde çekim bilgisi, dışında özgün ad kalmaz (öykünücüde `adb root` ister)."""
    ready(); photo("IMG_0002.jpg"); b = data("/sdcard/DCIM/Camera/IMG_0002.jpg"); assert b"iPhone 16" in b[:4096]
    tap("Paylaş"); tap("Bilgisiz paylaş"); time.sleep(2.5); kare()
    l = [x for x in sh(f"find /data/data/{PKG}/cache /data/data/{PKG}/files -type f", ok=False).split() if x.lower().endswith((".jpg", ".jpeg"))]; print("  dosyalar:", l); assert l
    for x in l:
        d = adb("exec-out", f"cat {x}", raw=True); assert d[:2] == b"\xff\xd8" and len(d) > 1000; assert b"iPhone" not in d and b"Exif" not in d and b"IMG_0002" not in x.encode(), x
    back()

def video():
    ready(); photo("VID_0001.mp4"); time.sleep(2); kare(); print("  video:", texts()[:24])
    n = names(uri="video"); 
    for t in ("Kırp", "Kes"):
        if find(t): tap(t); break
    time.sleep(1.5); kare(); print("  kesme:", texts()[:16]); swipe(90, 1900, 400, 1900, 400)
    tap("Kopyayı kaydet"); time.sleep(12); new = [x for x in names(uri="video") if x not in n]; print("  çıktı:", new); assert new, texts()

def benzer():
    ready(); tap("Araçlar"); tap("Benzer fotoğraflar"); time.sleep(.8); tap("Taramayı başlat"); time.sleep(6); kare(); t = texts(); print("  benzer:", t[:20])
    assert any("kopya.jpg" in x for x in t), t

def disaridan():
    ready(); i = [r["_id"] for r in rows(cols="_id:_display_name") if r["_display_name"] == "IMG_0004.jpg"][0]
    sh(f"am start -W -a android.intent.action.VIEW -d content://media/external/images/media/{i} -t image/jpeg --grant-read-uri-permission -n {PKG}/.OpenActivity"); time.sleep(2); kare(); print("  dışarıdan:", texts())
    assert find("Düzenle"), texts(); back()

def ingilizce():
    sh("cmd uimode night yes"); ready(dil="en-US"); kare()
    for t in ("Albums", "Search", "Tools"): tap(t); time.sleep(.5); kare(); assert not [x for x in texts() if any(c in x for c in "ğşıİ")], texts()
    sh("cmd uimode night no")

def pick(n):
    """İlk `n` fotoğrafı seçer."""
    tap("Seç"); v = [b for s, b, _ in nodes() if s.startswith("Fotoğraf,")][:n]
    for b in v: sh(f"input tap {(b[0] + b[2]) // 2} {(b[1] + b[3]) // 2}"); time.sleep(.2)
    wait(f"{n} seçili", True)

def kolaj():
    ready(); n = names(); pick(4); tap("Diğer"); tap("Kolaj yap"); time.sleep(2); kare(); tap("Yerleşimi değiştir"); time.sleep(.8); tap("Kolajı kaydet"); time.sleep(5)
    new = [x for x in rows(cols="_display_name:width:height") if x["_display_name"] not in n]; print("  çıktı:", new); assert len(new) == 1

def slayt():
    ready(); tap("Araçlar"); tap("Slayt gösterisi"); time.sleep(2.5); kare(); a = screen(); time.sleep(5); b = screen()
    assert any(a(x, y) != b(x, y) for x in range(100, 1000, 90) for y in range(900, 1500, 60)), "slayt ilerlemedi"

def yan():
    ready(); sh("cmd window user-rotation lock 1"); time.sleep(2)
    try:
        kare(); b = max(b[2] for _, b, _ in nodes()); assert b > 2000, f"ekran dönmedi: {b}"; swipe(1100, 900, 1100, 300, 500); tap([s for s, b, _ in nodes() if s.startswith('Fotoğraf,') and 200 < (b[1] + b[3]) / 2 < 800][0]); wait('Bilgi'); time.sleep(1); kare(); tap("Düzenle"); time.sleep(1.5); kare(); assert find("Kopyayı kaydet") and find("Kırp"), texts()
    finally: sh("cmd window user-rotation free"); time.sleep(1)

def sil():
    """Kalıcı silme Android'in onayından geçer; reddedilince dosya durur."""
    ready(); g = [x for x in names() if x.endswith("-yeni.jpg")]; assert g, "önce `dosya` akışı"
    photo(g[0]); tap("Sil"); time.sleep(1); [tap(t) for t in ("DENY", "Deny") if find(t)][:1]; time.sleep(.8); assert g[0] in names(), "reddedilen silindi"

def grant(on, *p):
    for x in p: sh(f"pm {'grant' if on else 'revoke'} {PKG} android.permission.{x}", ok=False)
ALL = ("READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO", "READ_MEDIA_VISUAL_USER_SELECTED", "ACCESS_MEDIA_LOCATION")

def izin():
    """İlk açılış izin ister; reddedilince ne yapılacağını söyler, seçili fotoğraflara izin verilince yalnız onlar görünür."""
    sh("pm clear " + PKG); grant(False, *ALL); sh(f"cmd locale set-app-locales {PKG} --locales tr-TR"); sh(f"am start -W -n {PKG}/.MainActivity"); time.sleep(1.5); kare(); print("  ilk ekran:", texts())
    assert find("İzin ver"), texts()
    tap("İzin ver"); time.sleep(1.5); s = texts(); print("  sistem:", s)
    allow("don’t allow", "don't allow"); time.sleep(1); kare(); print("  red:", texts()); assert find("Seç") == [], "izinsiz galeri açıldı"
    grant(True, "READ_MEDIA_VISUAL_USER_SELECTED"); sh("am force-stop " + PKG); sh(f"am start -W -n {PKG}/.MainActivity"); time.sleep(2); kare(); s = texts(); print("  kısmi:", s); assert find("Tümüne izin ver", True), s
    grant(True, *ALL); ready()

def qr():
    """Fotoğraftaki kod okunur; bağlantı kendiliğinden açılmaz, adresi gösterilir."""
    f = os.environ["QR"]; adb("push", f, "/sdcard/DCIM/Camera/KOD_1.png"); sh("content call --method scan_volume --uri content://media --arg external_primary"); time.sleep(1)
    ready(); photo("KOD_1.png"); tap("Diğer"); tap("QR ya da barkod oku"); wait("https://example.com/better?a=1", sec=10); wait("example.com adresini aç"); kare()
    assert sh("dumpsys activity activities | grep -m1 topResumedActivity").count(PKG), "bağlantı kendiliğinden açıldı"
    sh("rm /sdcard/DCIM/Camera/KOD_1.png; content call --method scan_volume --uri content://media --arg external_primary")

def kilit():
    """Kilit açıkken içerik görünmez; yanlış PIN açmaz, doğru PIN açar."""
    sh("locksettings set-pin 1111")
    try:
        ready(); tap("Ayarlar"); line_to("Better'ı kilitle"); tap("Better'ı kilitle"); time.sleep(1.5); sh("input text 1111; input keyevent 66"); time.sleep(1.5)
        sh("am force-stop " + PKG); sh(f"am start -W -n {PKG}/.MainActivity"); time.sleep(2); s = texts(); print("  kilitli:", s); assert not find("Seç"), "kilitliyken galeri görünüyor"
        if find("Kilidi aç"): tap("Kilidi aç"); time.sleep(1.5)
        sh("input text 9999; input keyevent 66"); time.sleep(1.5); assert not find("Seç"), "yanlış PIN açtı"
        sh("input text 1111; input keyevent 66"); time.sleep(2); wait("Seç")
    finally: sh("locksettings clear --old 1111", ok=False); sh("pm clear " + PKG)

def oynatma():
    """Hız, kareyi fotoğraf olarak kaydetme, altyazı ve küçük pencere."""
    ready(); photo("VID_0001.mp4"); time.sleep(1.5); n = names()
    tap("Video seçenekleri"); time.sleep(.6); kare(); print("  seçenekler:", texts()); tap("1.5", True) if find("1.5", True) else tap("1,5", True); time.sleep(.4)
    tap("Bu kareyi fotoğraf olarak kaydet"); time.sleep(4); new = [x for x in names() if x not in n]; print("  kare:", new); assert len(new) == 1, new
    if not find("Küçük pencerede izle"): tap("Video seçenekleri")
    tap("Küçük pencerede izle"); time.sleep(2.5); s = sh("dumpsys activity activities"); assert "mode=pinned" in s or "windowingMode=pinned" in s, "küçük pencere açılmadı"; kare(); sh("am force-stop " + PKG)

def kalici():
    """Çöpteki dosya yalnız onaydan sonra kalıcı silinir."""
    g = [x for x in names() if x.endswith("-yeni.jpg")]
    if not g: dosya(); g = [x for x in names() if x.endswith("-yeni.jpg")]
    ready(); photo(g[0]); tap("Sil"); allow(); time.sleep(1.5); assert g[0] not in names(); ready(); tap("Albümler"); line_to("Çöp kutusu"); tap("Çöp kutusu", True); time.sleep(1.2); print("  çöp:", texts()[:20]); kare()
    trash = lambda: [x for x in sh("find /sdcard/ -name '.trashed-*'", ok=False).split("\n") if g[0] in x]; assert trash(), "çöpte dosya yok"
    tap(next(s for s, _, _ in nodes() if s.startswith("Fotoğraf,") and g[0] in s)); time.sleep(1); print("  açık:", texts()); kare()
    t = next(x for x in ("Kalıcı sil", "Kalıcı olarak sil", "Sil") if find(x, True)); tap(t, True); allow(); time.sleep(1.5)
    assert not trash(), f"kalıcı silinmedi: {trash()}"

FLOWS = [duzenle, cop, album, gizli, dosya, paylas, video, benzer, disaridan, ingilizce, kolaj, slayt, yan, sil, izin, qr, kilit, oynatma, kalici]
if __name__ == "__main__":
    want = sys.argv[1:]; bad = 0
    for f in FLOWS:
        if want and f.__name__ not in want: continue
        t = time.time()
        try:
            f(); c = crash(); assert not c, c; print(f"TAMAM  {f.__name__}  {time.time() - t:.0f} s", flush=True)
        except Exception as e:
            bad += 1; kare(); print(f"DÜŞTÜ  {f.__name__}: {type(e).__name__}: {str(e)[:900]}", flush=True)
    import cihaz
    if cihaz._K: tabaka(os.environ.get("TABAKA", "tabaka.png"))
    sys.exit(bad)
