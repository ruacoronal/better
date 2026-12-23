"""Çok fotoğraflı galeride açılış, kaydırma ve bellek ölçümü: `python testler/hiz.py [çıktı.png]`."""
import sys, os, time, re, statistics
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cihaz import *
def mem(): return int(re.search(r"TOTAL PSS:\s+(\d+)", sh("dumpsys meminfo " + PKG))[1]) // 1024
def ms(t): m = re.search(r"\+(?:(\d+)s)?(\d+)ms", t); return int(m[1] or 0) * 1000 + int(m[2])
start(); time.sleep(6); first, full = [], []
for _ in range(7):
    sh("am force-stop " + PKG); adb("logcat", "-b", "all", "-c", ok=False); time.sleep(.8); sh(f"am start -W -n {PKG}/.MainActivity"); time.sleep(2.5)
    l = adb("logcat", "-d", "-s", "ActivityTaskManager")
    first += [ms(x) for x in l.splitlines() if "Displayed " + PKG in x]; full += [ms(x) for x in l.splitlines() if "Fully drawn " + PKG in x]
print("ilk kare ms   :", statistics.median(first), sorted(first)); print("galeri dolu ms:", statistics.median(full), sorted(full)); print("bellek MB:", mem())
c = lambda: sum(map(int, sh(f"cat /proc/$(pidof {PKG})/stat").rsplit(")", 1)[1].split()[11:13])) * 10
a = c(); [sh("input swipe 540 1700 540 700 300") or time.sleep(.5) for _ in range(8)]; print("8 kaydırmada işlemci ms:", c() - a, " bellek MB:", mem())
print("çökme:", crash() or "yok")
if len(sys.argv) > 1: kare(); tabaka(sys.argv[1])
