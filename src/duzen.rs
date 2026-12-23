//! Düzenleme akışları: çoklu seçim, yeniden adlandırma, taşıma/kopyalama, geri alma, puanlama,
//! yan yana karşılaştırma ve yazdırma.
use crate::dil::tr;
use crate::trf;
use crate::album::Al;
use crate::app::*;
use crate::decode::{decode, Req};
use crate::dosya::{self, Step, Undo};
use crate::gfx::{r, Ts, BLACK, C, R, WHITE};
use crate::icons;
use crate::items::Item;
use crate::loader::Msg;
use crate::shell;
use crate::export::Fmt;
use crate::formats::Kind;
use crate::guvenli::{stopped, Out};
use crate::util::{ext_of, file_name};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::Matrix3x2;

/// Yıldızlar: dosyalara dokunulmaz, Better'ın ayar klasöründe tutulur.
pub struct Rates {
    file: PathBuf,
    pub m: HashMap<PathBuf, u8>,
    /// Dosya açılışta okunamadı: `m` eksik, puanlar diskte duruyor.
    blind: bool,
}
impl Rates {
    pub fn load(dir: &Path) -> Rates {
        let file = dir.join("puanlar.tsv");
        let r = Self::read(&file);
        Rates { blind: r.is_err(), m: r.unwrap_or_default(), file }
    }
    fn read(f: &Path) -> std::io::Result<HashMap<PathBuf, u8>> {
        let one = |l: &str| {
            let (p, n) = l.rsplit_once('\t')?;
            Some((PathBuf::from(p), n.parse().ok().filter(|n| (1..=5).contains(n))?))
        };
        Ok(crate::guvenli::read_text(f)?.lines().filter_map(one).collect())
    }
    /// Başka pencerenin yazdığı kaybolmasın diye değişiklik dosyanın güncel hâline uygulanır.
    /// Dosya okunamıyor ya da yazılamıyorsa hiçbir puan değişmez.
    pub fn edit(&mut self, f: impl FnOnce(&mut HashMap<PathBuf, u8>)) -> std::io::Result<()> {
        crate::guvenli::locked("puanlar", || {
            let mut m = Self::read(&self.file)?;
            f(&mut m);
            m.retain(|_, n| *n > 0);
            let mut v: Vec<_> = m.iter().map(|(p, n)| format!("{}\t{n}\n", p.display())).collect();
            v.sort();
            let _ = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")));
            crate::util::write_atomic(&self.file, v.concat().as_bytes())?;
            (self.m, self.blind) = (m, false);
            Ok(())
        })
    }
    pub fn get(&self, p: &Path) -> u8 {
        self.m.get(p).copied().unwrap_or(0)
    }
}
/// Arka planda biten dosya işleminin sonucu.
#[derive(Default)]
pub struct Did {
    /// (eski yer, yeni yer); kopyada boş.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Geri alınarak dönenler: açık klasördense listeye eklenir.
    pub back: Vec<Item>,
    pub undo: Option<Undo>,
    /// Çöp kutusuna gidenler.
    pub gone: Vec<PathBuf>,
    /// Eski yerine dönemeyen dosya.
    pub stuck: Option<PathBuf>,
}
/// Çöp kutusu işlemi tek iş parçacıklı bir COM ortamı ister; işler kendi ortamını kurar.
fn recycle_here(hwnd: isize, v: &[PathBuf]) -> Vec<(PathBuf, Option<PathBuf>)> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    dosya::recycle(windows::Win32::Foundation::HWND(hwnd as *mut _), v)
}
/// Çöp kutusuna taşır; geri alma adımlarını (varsa puanıyla) ve bildirimi hazırlar.
fn throw_away(hwnd: isize, v: &[PathBuf], rated: &[(PathBuf, Step)]) -> (Did, Result<String, String>) {
    let gone = recycle_here(hwnd, v);
    let text = gone_text(v, gone.len());
    let mut steps = vec![];
    for (p, b) in &gone {
        if let Some(bin) = b {
            steps.push(Step::Restore { bin: bin.clone(), to: p.clone() });
            steps.extend(rated.iter().filter(|r| r.0 == *p).map(|r| r.1.clone()));
        }
    }
    let undo = (!steps.is_empty()).then(|| Undo { what: tr("Silme", "Delete").into(), steps });
    (Did { undo, gone: gone.into_iter().map(|g| g.0).collect(), ..Default::default() }, text)
}
/// `v` içinden `n` dosya gittiyse gösterilecek bildirim.
fn gone_text(v: &[PathBuf], n: usize) -> Result<String, String> {
    if n < v.len() {
        Err(if v.len() == 1 { tr("Dosya silinemedi; başka bir program kullanıyor olabilir", "The file couldn't be deleted; another program may be using it").into() } else { trf!("{} dosya silinemedi; başka bir program kullanıyor olabilir", "{} files couldn't be deleted; another program may be using them", v.len() - n) })
    } else {
        Ok(if n == 1 { trf!("{} çöp kutusuna taşındı", "{} moved to the Recycle Bin", file_name(&v[0])) } else { trf!("{n} dosya çöp kutusuna taşındı", "{n} files moved to the Recycle Bin") })
    }
}
/// Seçilenlerin yanında giden eş dosyaları (RAW, .xmp, .aae) bildirime ekler.
fn linked(groups: &[Vec<PathBuf>], v: &[PathBuf]) -> String {
    match groups.iter().map(|g| g.len()).sum::<usize>().saturating_sub(v.len()) {
        0 => String::new(),
        1 => tr(" (1 eş dosyayla birlikte)", " (with 1 linked file)").into(),
        n => trf!(" ({n} eş dosyayla birlikte)", " (with {n} linked files)"),
    }
}
pub fn stars(n: u8) -> String {
    "★".repeat(n as usize) + &"☆".repeat(5 - n.min(5) as usize)
}
const RECENT: usize = 8;

/// Bir dosyayı klasöre çevirir, yazılan sayfa sayısını döndürür. Çok sayfalı belgeler (PDF, çizgi roman, TIFF)
/// `ad-sayfalar` klasörüne bütün sayfalarıyla yazılır; tek sayfa bile eksik kalırsa hata sayılır.
fn convert_file(p: &Path, dir: &Path, f: Fmt, q: f32, max: u32, keep: bool, look: Option<&crate::duzelt::Look>, prog: &dyn Fn(f32)) -> Result<usize, String> {
    let to = dir.join(p.file_name().unwrap_or_default());
    let one = |o: crate::decode::Out, out: &Out| {
        let mut o = o.pix;
        if max > 0 && o.w.max(o.h) > max {
            let (w, h) = crate::decode::fit((o.w, o.h), (max, max));
            o = Arc::new(crate::decode::shrink(&o, w, h));
        }
        if let Some(l) = look {
            let q = Arc::try_unwrap(o).unwrap_or_else(|a| copy_pix(&a));
            o = Arc::new(crate::studyo::finish(q, l, (0, false, false))?);
        }
        let x = if keep { crate::export::carry_exif(p, o.w, o.h) } else { None };
        crate::export::save_with(&o, out, f, q, x.as_deref()).map(|_| ())
    };
    let rq = Req::open(p);
    let first = decode(&rq)?;
    let n = if crate::formats::kind_at(p).paged() || matches!(ext_of(p).as_str(), "tif" | "tiff") { first.info.pages.max(1) } else { 1 };
    if n == 1 {
        return one(first, &Out::beside(&to, "", f.ext())).map(|_| 1);
    }
    let d = sibling_dir(&to, tr("-sayfalar", "-pages"))?;
    let name = |i: u32| Out::beside(&d.join(trf!("sayfa-{:03}", "page-{:03}", i + 1)), "", f.ext());
    one(first, &name(0))?;
    for i in 1..n {
        if stopped() {
            return Err(crate::guvenli::STOPPED.into());
        }
        prog(i as f32 / n as f32);
        one(decode(&Req { page: i, ..rq.clone() })?, &name(i))?;
    }
    Ok(n as usize)
}

impl App {
    /// Komutların uygulanacağı dosyalar: ızgarada seçilenler, yoksa bulunulan öğe.
    pub fn targets(&mut self) -> Vec<Item> {
        let v: Vec<Item> = match self.screen {
            Screen::Browse => {
                // Süzgeç az önce değiştiyse ızgara henüz yeniden çizilmemiş olabilir.
                self.refilter();
                self.home.chosen(&self.items).into_iter().map(|i| self.items[i].clone()).collect()
            }
            Screen::View => self.items.get(self.active()).cloned().into_iter().collect(),
            Screen::Home => vec![],
        };
        v.into_iter().filter(|i| !i.url).collect()
    }
    /// Karşılaştırmada etkin taraf, değilse açık öğe.
    pub fn active(&self) -> usize {
        self.sides().get(self.cmp_at).copied().unwrap_or(self.idx)
    }

    // ---------------------------------------------------------------- seçim
    pub fn pick(&mut self, i: usize) {
        let (ctrl, shift) = std::mem::take(&mut self.mods);
        // Seçim sürerken düz tıklama da seçer, dosyayı açmaz.
        if ctrl || shift || !self.home.sels.is_empty() {
            return self.select(i, shift);
        }
        self.from = Screen::Browse;
        self.show(i)
    }
    pub fn select(&mut self, i: usize, range: bool) {
        self.refilter();
        let Some(it) = self.items.get(i) else { return };
        if it.url {
            return;
        }
        if range {
            let (a, b) = (self.home.anchor.min(i), self.home.anchor.max(i));
            self.home.sels = self.home.vis.iter().filter(|j| (a..=b).contains(*j)).map(|j| self.items[*j].path.clone()).collect();
        } else {
            let p = it.path.clone();
            if !self.home.sels.remove(&p) {
                self.home.sels.insert(p);
            }
            self.home.anchor = i;
        }
        self.home.sel = i;
    }
    pub fn select_all(&mut self) {
        self.refilter();
        self.home.sels = self.home.vis.iter().map(|i| &self.items[*i]).filter(|i| !i.url).map(|i| i.path.clone()).collect();
    }

    // ---------------------------------------------------------------- çöp kutusu ve liste
    /// Oynayan dosyanın kilidini bırakır ve bulunduğu saniyeyi döndürür.
    fn release(&mut self, v: &[PathBuf]) -> Option<f64> {
        if !self.video || !self.item().is_some_and(|i| v.contains(&i.path)) {
            return None;
        }
        let t = self.p.num("time-pos");
        self.mark();
        self.p.stop();
        std::thread::sleep(Duration::from_millis(120));
        Some(t)
    }
    fn reopen(&mut self, at: Option<f64>) {
        let Some(t) = at else { return };
        if self.screen == Screen::View {
            self.start_from = Some(t);
            let i = self.idx;
            self.show(i);
        }
    }
    pub fn delete(&mut self) {
        let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
        if v.is_empty() {
            return;
        }
        let at = self.release(&v);
        let mut rated: Vec<(PathBuf, Step)> = v.iter().map(|p| (p.clone(), self.rates.get(p))).filter(|r| r.1 > 0).map(|(p, n)| (p.clone(), Step::Rate(p, n))).collect();
        rated.extend(self.book.shelf.places(&v).into_iter().map(|(k, p)| (p.clone(), Step::Shelf(k, crate::album::Put::Add(vec![p])))));
        // Windows dosya başına birkaç milisaniye harcar: birkaç dosya anında, çoğu arka planda gider.
        if v.len() > 3 {
            self.home.sels.clear();
            let h = self.hwnd.0 as isize;
            return self.job(tr("Çöp kutusuna taşınıyor", "Moving to the Recycle Bin"), move |tx, _| {
                let (d, r) = throw_away(h, &v, &rated);
                tx.send(Msg::Did(d));
                r.map(|t| (t, None))
            });
        }
        let (d, r) = throw_away(self.hwnd.0 as isize, &v, &rated);
        if d.gone.is_empty() {
            self.reopen(at);
        }
        self.did(d);
        match r {
            Ok(t) => self.say(t),
            Err(e) => self.oops(e),
        }
        if let Some(u) = self.undone.take() {
            self.remember(u);
        }
    }
    /// Geri alınabilecek işi saklar; bildirimde "Geri al" düğmesi çıkar.
    pub fn remember(&mut self, u: Undo) {
        self.undos.push(u);
        if self.undos.len() > 50 {
            self.undos.remove(0);
        }
        if let Some(t) = &mut self.toast {
            t.undo = !t.bad;
            t.until = t.until.max(Instant::now() + Duration::from_secs(6));
        }
    }
    /// Klasörden giden dosyaları listeden düşürür, ekrandaki yer korunur.
    fn remove(&mut self, v: &HashSet<PathBuf>) {
        self.home.dirty = true;
        let old = self.active();
        let sides = self.cmp_paths();
        let left_gone = sides.first().is_some_and(|p| v.contains(p));
        let (idx, sel) = (self.idx, self.home.sel);
        let before = |s: &Self, k: usize| s.items.iter().take(k).filter(|i| v.contains(&i.path)).count();
        let (di, ds, da) = (before(self, idx), before(self, sel), before(self, old));
        self.items.retain(|i| !v.contains(&i.path));
        self.home.sels.retain(|p| !v.contains(p));
        self.home.anchor = 0;
        if self.items.is_empty() {
            return self.go_home();
        }
        let n = self.items.len();
        self.home.sel = (sel - ds).min(n - 1);
        self.idx = (idx - di).min(n - 1);
        if self.screen != Screen::View {
            return;
        }
        if self.cmp.is_none() {
            if left_gone {
                let i = self.idx;
                self.show(i);
            }
            return;
        }
        // Karşılaştırmada silinen göze sıradaki fotoğraf gelir; benzerler grubunda yalnız o grubun kalanı.
        let mut now: Vec<Option<usize>> = sides.iter().map(|p| self.items.iter().position(|i| &i.path == p)).collect();
        for k in 0..now.len() {
            if now[k].is_none() {
                let g = self.alike.at(&sides[k]);
                now[k] = (0..n).map(|j| (old - da + j) % n).find(|j| {
                    let i = &self.items[*j];
                    !now.contains(&Some(*j)) && i.kind.is_image() && !i.kind.paged() && (self.source != Source::Alike || self.alike.at(&i.path) == g)
                });
            }
        }
        let now: Vec<usize> = now.into_iter().flatten().collect();
        if now.len() < 2 {
            self.cmp = None;
            let i = now.first().copied().unwrap_or(self.idx);
            self.show(i);
        } else {
            let at = self.cmp_at;
            if left_gone {
                self.show(now[0]);
            }
            self.idx = now[0];
            (self.cmp, self.cmp_more) = (Some(now[1]), now[2..].to_vec());
            self.cmp_at = at.min(now.len() - 1);
        }
        self.preload();
    }

    // ---------------------------------------------------------------- yeniden adlandırma
    pub fn ask_name(&mut self) {
        let v = self.targets();
        let Some(f) = v.first() else { return };
        let s = f.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.naming = v.iter().map(|i| i.path.clone()).collect();
        self.ask_for = Ask::Name;
        self.menu = None;
        self.url = Some(Field { caret: s.chars().count(), text: s, all: true });
    }
    /// Penceredeki adı uygular; `false` ise pencere açık kalmalı.
    pub fn rename_to(&mut self, s: &str) -> bool {
        if let Err(e) = dosya::check_name(s) {
            self.oops(e);
            return false;
        }
        let v = std::mem::take(&mut self.naming);
        let many = v.len() > 1;
        let at = self.release(&v);
        let (mut done, mut err, mut k) = (vec![], None, 0);
        let groups = dosya::groups(&v);
        for g in &groups {
            let name = loop {
                k += 1;
                let t = if many { format!("{s} ({k})") } else { s.to_string() };
                if !many || dosya::free_for(g, &t) {
                    break t;
                }
            };
            match dosya::rename_group(g, &name) {
                Ok(m) => done.extend(m),
                Err((e, left)) => {
                    self.stuck = left.first().map(|m| m.1.clone());
                    done.extend(left);
                    err = Some(e);
                    break;
                }
            }
        }
        let extra = linked(&groups, &v);
        self.relocated(&done);
        self.reopen(at);
        if !done.is_empty() {
            self.say(if !many { trf!("Yeni ad: {}{extra}", "New name: {}{extra}", file_name(&done[0].1)) } else { trf!("{} dosya yeniden adlandırıldı", "{} files renamed", done.len()) });
            self.remember(Undo { what: tr("Yeniden adlandırma", "Rename").into(), steps: done.iter().rev().map(|(a, b)| Step::Back { now: b.clone(), was: a.clone() }).collect() });
        }
        let ok = err.is_none();
        if let Some(e) = err {
            if !many && done.is_empty() {
                self.naming = v;
            }
            self.oops(e);
        }
        self.after_move();
        ok || many || !done.is_empty()
    }
    /// İşin bildirimini tamamlar: eski yerine dönemeyen dosya gösterilebilir, taşınamayan puan söylenir.
    pub fn after_move(&mut self) {
        if let (Some(p), Some(t)) = (self.stuck.take(), &mut self.toast) {
            (t.file, t.until) = (Some(p), Instant::now() + Duration::from_secs(15));
        }
        let Some(w) = self.unrated.take() else { return };
        let old = self.toast.take();
        let undo = old.as_ref().is_some_and(|t| t.undo);
        self.oops(old.filter(|t| t.bad).map_or(w.clone(), |t| format!("{}. {w}", t.text)));
        if let Some(t) = &mut self.toast {
            t.undo = undo;
        }
    }
    /// Yeri değişen dosyaların puanı ve izleme geçmişi yeni yola geçer. Arayüze dokunmaz.
    fn carry(&mut self, v: &[(PathBuf, PathBuf)]) {
        for (a, b) in v {
            self.store.moved(&a.to_string_lossy(), &b.to_string_lossy());
        }
        if let Err(e) = self.book.shelf.moved(v) {
            self.unrated = Some(trf!("Dosyanın yeri değişti ama albüm ve etiketleri taşınamadı: {e}", "The file has moved, but its albums and tags couldn't follow: {e}"));
        }
        if !v.is_empty() && (self.rates.blind || v.iter().any(|(a, _)| self.rates.m.contains_key(a))) {
            let r = self.rates.edit(|x| {
                for (a, b) in v {
                    if let Some(n) = x.remove(a) {
                        x.insert(b.clone(), n);
                    }
                }
            });
            if let Err(e) = r {
                self.unrated = Some(trf!("Dosyanın yeri değişti ama puanı taşınamadı: {e}", "The file has moved, but its rating couldn't follow: {e}"));
            }
        }
    }
    /// Silinen dosyaların puanı, albüm ve etiketleri de gider.
    fn unrate(&mut self, gone: &HashSet<PathBuf>) {
        self.book.shelf.gone(gone);
        if self.rates.m.keys().any(|k| gone.contains(k)) {
            let _ = self.rates.edit(|m| m.retain(|k, _| !gone.contains(k)));
        }
    }
    /// Kapanış: işler bittikten sonra, penceresi kalmadığı için işlenememiş dosya sonuçlarını kayıtlara geçirir.
    /// Öteki iletiler atılır: fotoğraf açabilir ya da oynatma başlatabilirler.
    pub fn last_moves(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            if let Msg::Did(d) = m {
                self.carry(&d.moved);
                self.unrate(&d.gone.into_iter().collect());
            }
        }
    }
    /// Yeri değişen dosyaların listesi, puanı, geçmişi ve hazır görüntüleri yeni ada geçer.
    pub fn relocated(&mut self, v: &[(PathBuf, PathBuf)]) {
        if v.is_empty() {
            return;
        }
        self.carry(v);
        self.alike.moved(v);
        let m: HashMap<&PathBuf, &PathBuf> = v.iter().map(|(a, b)| (a, b)).collect();
        let here = if let Source::Folder(d) = &self.source { Some(d.clone()) } else { None };
        let mut out = HashSet::new();
        for i in &mut self.items {
            if let Some(to) = m.get(&i.path) {
                if here.as_deref().is_some_and(|d| to.parent() != Some(d)) {
                    out.insert(i.path.clone());
                } else {
                    // Uzantı değişmez; türünü anlamak için dosyayı yeniden açmaya gerek yok.
                    (i.path, i.title) = ((*to).clone(), file_name(to));
                }
            }
        }
        self.home.sels = self.home.sels.iter().map(|p| m.get(p).map_or(p.clone(), |t| (*t).clone())).collect();
        self.rekey(&m);
        self.home.dirty = true;
        if !out.is_empty() {
            self.remove(&out);
        }
    }

    // ---------------------------------------------------------------- taşıma ve kopyalama
    pub fn recent_dirs(&self) -> Vec<PathBuf> {
        self.st.get("son_klasorler").unwrap_or("").split('|').filter(|s| !s.is_empty()).map(PathBuf::from).collect()
    }
    /// `at`: son klasörlerdeki sıra; `None` ise klasör sorulur.
    pub fn send_to(&mut self, mv: bool, at: Option<usize>) {
        let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
        if v.is_empty() {
            return;
        }
        let dir = match at {
            Some(i) => self.recent_dirs().into_iter().nth(i),
            None => shell::open_dialog(self.hwnd, shell::Pick::Folder),
        };
        let Some(dir) = dir else { return };
        if !dir.is_dir() {
            return self.oops(trf!("{} klasörüne ulaşılamıyor", "The folder {} can't be reached", file_name(&dir)));
        }
        let mut last = self.recent_dirs();
        last.retain(|d| *d != dir);
        last.insert(0, dir.clone());
        last.truncate(RECENT);
        self.st.set("son_klasorler", last.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("|"));
        let v = if mv { dosya::outside(v, &dir) } else { v };
        if v.is_empty() {
            return self.say(tr("Dosya zaten bu klasörde", "The file is already in this folder"));
        }
        if mv {
            self.release(&v);
        }
        self.home.sels.clear();
        self.job(if mv { tr("Taşınıyor", "Moving") } else { tr("Kopyalanıyor", "Copying") }, move |tx, id| {
            let groups = if mv { dosya::groups(&v) } else { v.iter().map(|p| vec![p.clone()]).collect() };
            let (mut done, n, mut err, mut stuck) = (vec![], v.len(), None, vec![]);
            for (k, g) in groups.iter().enumerate() {
                // Sınama: taşıma, ortasında kapatılabilecek kadar yavaşlar.
                #[cfg(feature = "arac")]
                if let Some(ms) = std::env::var("BETTER_YAVAS").ok().and_then(|s| s.parse().ok()) {
                    std::thread::sleep(Duration::from_millis(ms));
                }
                // Aynı sürücüde taşıma tek adımdır, kendi içinde durdurulamaz; dosyalar arasında bakılır.
                if crate::guvenli::stopped() {
                    err = Some(crate::guvenli::STOPPED.to_string());
                    break;
                }
                match dosya::send_group(g, &dir, mv, &|f| tx.send(Msg::Progress(id, (k as f32 + f) / groups.len() as f32))) {
                    Ok(m) => done.extend(m),
                    Err((e, left)) => {
                        (err, stuck) = (Some(e), left);
                        break;
                    }
                }
            }
            let c = done.iter().filter(|d: &&(PathBuf, PathBuf)| v.contains(&d.0)).count();
            let left = stuck.first().map(|m: &(PathBuf, PathBuf)| m.1.clone());
            done.extend(stuck);
            let steps = done.iter().rev().map(|(a, b)| if mv { Step::Back { now: b.clone(), was: a.clone() } } else { Step::Drop(b.clone()) }).collect();
            let extra = linked(&groups, &v);
            let first = done.first().map(|d| d.1.clone());
            let undo = (!done.is_empty()).then(|| Undo { what: if mv { tr("Taşıma", "Move") } else { tr("Kopyalama", "Copy") }.into(), steps });
            let r = match err {
                Some(e) if c > 0 && e == crate::guvenli::STOPPED => Ok((trf!("İşlem durduruldu, {c}/{n} dosya tamamlandı", "Task stopped, {c}/{n} files done"), None)),
                Some(e) if c > 0 => Err(trf!("{e} ({c}/{n} tamamlandı)", "{e} ({c}/{n} done)")),
                Some(e) => Err(e),
                None => Ok((trf!("{} {} klasörüne {}{extra}", "{0} {2} to {1}{extra}", if n == 1 { file_name(&v[0]) } else { trf!("{n} dosya", "{n} files") }, file_name(&dir), if mv { tr("taşındı", "moved") } else { tr("kopyalandı", "copied") }), first)),
            };
            tx.send(Msg::Did(Did { moved: if mv { done } else { vec![] }, undo, stuck: left, ..Default::default() }));
            r
        });
    }
    /// Son düzenlemeyi geri alır.
    pub fn undo(&mut self) {
        if !self.jobs.is_empty() {
            return self.say(tr("Süren işlem bitince geri alabilirsiniz", "You can undo once the current task finishes"));
        }
        let Some(u) = self.undos.pop() else { return self.say(tr("Geri alınacak bir işlem yok", "There's nothing to undo")) };
        let now: Vec<PathBuf> = u.steps.iter().filter_map(|s| if let Step::Back { now, .. } | Step::Drop(now) = s { Some(now.clone()) } else { None }).collect();
        self.release(&now);
        let what = u.what;
        let (mut files, mut copies, mut rate, mut shelf) = (vec![], vec![], vec![], vec![]);
        for s in u.steps {
            match s {
                Step::Drop(p) => copies.push(p),
                Step::Rate(p, n) => rate.push((p, n)),
                Step::Shelf(k, p) => shelf.push((k, p)),
                s => files.push(s),
            }
        }
        // Yapılamayan adımlar yığına geri konur; Ctrl+Z ile yeniden denenir.
        let (mut left, mut err) = (vec![], None);
        if !rate.is_empty() {
            if let Err(e) = self.rates.edit(|m| m.extend(rate.iter().cloned())) {
                err = Some(trf!("Puan kaydedilemedi: {e}", "The rating couldn't be saved: {e}"));
                left.extend(rate.into_iter().map(|(p, n)| Step::Rate(p, n)));
            }
            self.home.dirty = true;
        }
        if !shelf.is_empty() {
            if let Err(e) = self.unshelve(&shelf) {
                err = Some(trf!("Albüm ve etiketler kaydedilemedi: {e}", "Albums and tags couldn't be saved: {e}"));
                left.extend(shelf.into_iter().map(|(k, p)| Step::Shelf(k, p)));
            }
        }
        if files.is_empty() && copies.is_empty() {
            match err {
                Some(e) => {
                    self.oops(e);
                    self.remember(Undo { what, steps: left });
                }
                None => self.say(trf!("{what} geri alındı", "{what} undone")),
            }
            return;
        }
        let h = self.hwnd.0 as isize;
        self.job(tr("Geri alınıyor", "Undoing"), move |tx, id| {
            copies.retain(|p| p.exists());
            let gone: Vec<PathBuf> = if copies.is_empty() { vec![] } else { recycle_here(h, &copies).into_iter().map(|g| g.0).collect() };
            let stuck: Vec<PathBuf> = copies.into_iter().filter(|p| !gone.contains(p)).collect();
            if !stuck.is_empty() {
                err = gone_text(&stuck, 0).err();
                left.extend(stuck.into_iter().map(Step::Drop));
            }
            let u = dosya::revert_all(files, &|f| tx.send(Msg::Progress(id, f)));
            left.extend(u.left);
            let back = u.back.iter().chain(u.moved.iter().map(|m| &m.1)).map(|p| Item::file(p)).collect();
            let undo = (!left.is_empty()).then(|| Undo { what: what.clone(), steps: left });
            tx.send(Msg::Did(Did { moved: u.moved, back, undo, gone, stuck: None }));
            u.err.or(err).map_or(Ok((trf!("{what} geri alındı", "{what} undone"), None)), Err)
        });
    }
    pub fn did(&mut self, d: Did) {
        self.relocated(&d.moved);
        self.stuck = d.stuck;
        self.undone = d.undo; // bitiş bildirimiyle birlikte saklanır
        if !d.gone.is_empty() {
            let gone: HashSet<PathBuf> = d.gone.into_iter().collect();
            self.unrate(&gone);
            self.remove(&gone);
        }
        if !d.back.is_empty() {
            self.shelf_again();
        }
        let mut v = d.back;
        let Source::Folder(dir) = self.source.clone() else { return };
        v.retain(|p| p.path.parent() == Some(&dir) && !matches!(p.kind, Kind::Unknown | Kind::Playlist) && !self.items.iter().any(|i| i.path == p.path));
        let Some(first) = v.first().map(|i| i.path.clone()) else { return };
        // Geri gelen dosya listeye döner; bakılan bir fotoğrafsa ekrana da gelir.
        let cur = self.item().map(|i| i.path.clone());
        self.items.extend(v);
        crate::items::sort(&mut self.items, self.sort);
        let at = |s: &Self, p: &Path| s.items.iter().position(|i| i.path == p);
        let i = at(self, &first).unwrap_or(0);
        self.cmp = None;
        self.home.dirty = true;
        if self.screen == Screen::View && self.items[i].kind.is_image() && !self.video {
            return self.show(i);
        }
        self.idx = cur.and_then(|c| at(self, &c)).unwrap_or(0);
        self.home.sel = i;
        self.home.reveal = true;
    }

    // ---------------------------------------------------------------- puan
    pub fn rate(&mut self, n: u8) {
        let v: Vec<PathBuf> = self.targets().into_iter().map(|i| i.path).collect();
        if v.is_empty() {
            return;
        }
        let steps = v.iter().map(|p| Step::Rate(p.clone(), self.rates.get(p))).collect();
        if let Err(e) = self.rates.edit(|m| m.extend(v.iter().map(|p| (p.clone(), n)))) {
            return self.oops(trf!("Puan kaydedilemedi: {e}", "The rating couldn't be saved: {e}"));
        }
        self.home.dirty = true;
        let s = if n == 0 { tr("Puan kaldırıldı", "Rating removed").to_string() } else { stars(n) };
        self.say(if v.len() == 1 { s } else { trf!("{s}  ·  {} dosya", "{s}  ·  {} files", v.len()) });
        self.undos.push(Undo { what: tr("Puan", "Rating").into(), steps });
    }

    // ---------------------------------------------------------------- karşılaştırma
    pub fn compare(&mut self) {
        if self.cmp.take().is_some() {
            self.v.fit = true;
            return self.preload();
        }
        let img = |s: &Self, i: usize| s.items.get(i).is_some_and(|i| i.kind.is_image() && !i.kind.paged());
        let v: Vec<usize> = if self.screen == Screen::Browse {
            self.refilter();
            self.home.chosen(&self.items).into_iter().filter(|i| img(self, *i)).take(4).collect()
        } else {
            let n = self.items.len();
            let next = (1..n).map(|k| (self.idx + k) % n).find(|i| img(self, *i)).filter(|_| img(self, self.idx));
            next.map(|i| vec![self.idx, i]).unwrap_or_default()
        };
        self.compare_these(v);
    }
    /// İki, üç ya da dört fotoğrafı yan yana açar.
    pub fn compare_these(&mut self, v: Vec<usize>) {
        if v.len() < 2 {
            return self.say(tr("Karşılaştırmak için iki, üç ya da dört fotoğraf seçin", "Select two, three or four photos to compare"));
        }
        if self.screen == Screen::Browse {
            self.from = Screen::Browse;
        }
        self.panel = None;
        self.show(v[0]);
        (self.cmp, self.cmp_more, self.cmp_at) = (Some(v[1]), v[2..].to_vec(), 1);
        self.preload();
    }
    /// Ekrandaki fotoğraflar, göz sırasıyla.
    pub fn sides(&self) -> Vec<usize> {
        let mut v = vec![self.idx];
        if let Some(c) = self.cmp {
            v.push(c);
            v.extend(&self.cmp_more);
        }
        v
    }
    /// Etkin taraftaki fotoğrafı değiştirir, ötekini atlar.
    pub fn cmp_step(&mut self, d: i32) {
        let (n, me, all) = (self.items.len() as i32, self.active() as i32, self.sides());
        if let Some(i) = (1..n).map(|k| (me + d * k).rem_euclid(n) as usize).find(|i| !all.contains(i) && self.items[*i].kind.is_image()) {
            self.cmp_set(i);
        }
    }
    pub fn cmp_set(&mut self, i: usize) {
        if self.sides().contains(&i) || !self.items.get(i).is_some_and(|i| i.kind.is_image()) {
            return;
        }
        match self.cmp_at {
            0 => {
                let c = self.cmp;
                self.show(i);
                self.cmp = c;
            }
            1 => self.cmp = Some(i),
            k => self.cmp_more[k - 2] = i,
        }
        self.preload();
    }
    pub fn cmp_paths(&self) -> Vec<PathBuf> {
        self.sides().into_iter().filter_map(|i| self.items.get(i)).map(|i| i.path.clone()).collect()
    }
    /// İlk göz dışındakiler: soldaki ilkle aynı bağıl yakınlık ve konumda çizilir.
    pub fn paint_cell(&mut self, n: usize) {
        let i = self.sides()[n];
        let Some(p) = self.items.get(i).map(|i| i.path.clone()) else { return };
        let (a, s) = (self.cells()[n], self.g.scale);
        let key = CKey::of(&Req::open(&p));
        let (cx, cy, rel) = self.dims().map_or((0.5, 0.5, 1.0), |d| (self.v.c.0 / d.0, self.v.c.1 / d.1, self.v.z / self.fit_z()));
        let vec = self.items[i].kind.vector();
        let Some(e) = self.cache.get(&key).and_then(|e| e.best()) else {
            if let Some(e) = self.cache.get(&key).and_then(|e| e.err.clone()) {
                let d = self.g.theme.dim;
                return self.g.text(&e, a.inset(30.0), Ts::new(13.0, 400).c().wrap(), d);
            }
            return self.spinner(a.cx(), a.cy(), 13.0);
        };
        let (dw, dh) = (e.info.nat.0 as f32, e.info.nat.1 as f32);
        let (tw, th, full) = (e.img.w as f32, e.img.h as f32, e.info.full);
        let fit = (a.w * s / dw).min(a.h * s / dh);
        let z = if vec || self.full { fit } else { fit.min(1.0) } * rel;
        let k = z / s;
        let (x0, y0) = (a.cx() - cx * dw * k, a.cy() - cy * dh * k);
        self.g.clip(a);
        if !e.img.opaque {
            self.g.checker(r(x0, y0, dw * k, dh * k));
        }
        let m = Matrix3x2 { M11: dw * k / tw, M12: 0.0, M21: 0.0, M22: dh * k / th, M31: x0, M32: y0 };
        self.g.draw_img(&e.img, m, 1.0, z >= 3.0 && tw >= dw * 0.99, None);
        self.g.unclip();
        // Yakınlaşınca sağ taraf da tam çözünürlüğünü ister.
        if !full && !vec && z * dw > tw * 1.04 && tw < dw {
            self.ask(Req::full(&p), 190);
        }
    }
    /// Adlar, puanlar ve etkin tarafın çerçevesi.
    pub fn paint_cmp_ui(&mut self) {
        if self.cmp.is_none() {
            return;
        }
        for (k, (h, i)) in self.cells().into_iter().zip(self.sides()).enumerate() {
            let Some(it) = self.items.get(i).cloned() else { continue };
            let n = self.rates.get(&it.path);
            let mut t = if n > 0 { format!("{}   {}", it.title, "★".repeat(n as usize)) } else { it.title.clone() };
            if self.source == Source::Alike && self.alike.best(&it.path) {
                t = format!("{t}   ({})", tr("öneri", "suggested"));
            }
            let w = (self.g.measure(&t, Ts::new(12.5, 600), h.w - 40.0).0 + 28.0).min(h.w - 12.0);
            let b = r(h.cx() - w / 2.0, h.y + 8.0, w, 28.0);
            self.g.panel(b, 14.0, 1.0, true);
            let (tc, ac) = (self.g.theme.text, self.g.theme.accent);
            self.g.text(&t, r(b.x + 8.0, b.y, b.w - 16.0, b.h), Ts::new(12.5, 600).c(), tc);
            if k == self.cmp_at {
                self.g.ring(h.inset(1.0), 8.0, ac, 2.0);
            }
        }
    }

    // ---------------------------------------------------------------- ızgara katmanları
    /// Seçim işareti ve yıldızlar.
    pub fn paint_marks(&mut self, i: usize, a: R, hover: f32) {
        if self.items[i].url {
            return;
        }
        let p = self.items[i].path.clone();
        let (on, n, any) = (self.home.sels.contains(&p), self.rates.get(&p), !self.home.sels.is_empty());
        if n > 0 {
            let w = 13.0 * n as f32 + 12.0;
            let b = r(a.right() - w - 8.0, a.bottom() - 28.0, w, 20.0);
            self.g.round(b, 6.0, BLACK.a(0.55));
            self.g.text(&"★".repeat(n as usize), b, Ts::new(12.0, 600).c(), C::hex(0xffd60a));
        }
        if on || any || hover > 0.0 {
            let c = r(a.x + 8.0, a.y + 8.0, 24.0, 24.0);
            let k = if on { 1.0 } else if any { 0.8 } else { hover };
            let ac = self.g.theme.accent;
            self.g.round(c, 12.0, if on { ac } else { BLACK.a(0.35 * k) });
            self.g.ring(c, 12.0, WHITE.a(0.9 * k), 1.5);
            if on {
                self.g.text(icons::CHECK, c, Ts::icon(14.0), WHITE);
            }
        }
    }
    /// Seçim işaretinin tıklama alanı (karonun üstünde olması için ayrı eklenir).
    pub fn mark_hot(&mut self, i: usize, a: R) {
        if !self.items[i].url {
            let on = self.home.sels.contains(&self.items[i].path);
            self.hot(r(a.x + 2.0, a.y + 2.0, 36.0, 36.0), Act::Mark(i), if on { tr("Seçimden çıkar", "Deselect") } else { tr("Seç", "Select") });
        }
    }
    pub fn paint_picked(&mut self) {
        let n = self.home.sels.len();
        if n == 0 {
            return;
        }
        let (w, h) = self.g.size();
        let t = trf!("{n} seçili", "{n} selected");
        let tw = self.g.measure(&t, Ts::new(13.0, 600), 200.0).0;
        let mut v: Vec<(&str, Act, &str)> = vec![];
        if (2..=4).contains(&n) {
            v.push((icons::COLUMNS, Act::Compare, tr("Yan yana karşılaştır (K)", "Compare side by side (K)")));
        }
        v.extend([
            (icons::STAR, Act::Menu(Menu::Rate), tr("Puan ver", "Rate")),
            (icons::ALBUM, Act::Menu(Menu::Album), tr("Albüme ekle (Ctrl+B)", "Add to album (Ctrl+B)")),
            (icons::TAG, Act::Al(Al::Tags), tr("Etiketler (Ctrl+G)", "Tags (Ctrl+G)")),
            (icons::RENAME, Act::Rename, tr("Yeniden adlandır (F2)", "Rename (F2)")),
            (icons::FOLDER, Act::Menu(Menu::MoveTo), tr("Klasöre taşı (F7)", "Move to folder (F7)")),
            (icons::COPY, Act::Menu(Menu::CopyTo), tr("Klasöre kopyala (F8)", "Copy to folder (F8)")),
            (icons::EXPORT, Act::Menu(Menu::Batch), tr("Dönüştür ve küçült", "Convert and resize")),
            (icons::TRASH, Act::Delete, tr("Çöp kutusuna taşı (Del)", "Move to Recycle Bin (Del)")),
            (icons::CLOSE, Act::Unpick, tr("Seçimi kaldır (Esc)", "Clear selection (Esc)")),
        ]);
        let bw = tw + 40.0 + v.len() as f32 * 40.0;
        let a = r((w - bw) / 2.0, h - 62.0, bw, 46.0);
        self.g.panel(a, 23.0, 1.0, true);
        self.hot(a, Act::Block, "");
        let c = self.g.theme.text;
        self.g.text(&t, r(a.x + 20.0, a.y, tw + 4.0, a.h), Ts::new(13.0, 600), c);
        for (k, (ic, act, tip)) in v.into_iter().enumerate() {
            self.ibtn(r(a.x + tw + 30.0 + k as f32 * 40.0, a.y + 5.0, 36.0, 36.0), ic, act, tip, false, 1.0);
        }
    }

    /// Seçili fotoğrafları seçilen klasöre kopya olarak çevirir. Hiçbir dosyanın üzerine yazılmaz.
    pub fn batch(&mut self, f: Fmt, max: u32) {
        let v: Vec<PathBuf> = self.targets().into_iter().filter(|i| i.kind.is_image()).map(|i| i.path).collect();
        if v.is_empty() {
            return self.say(tr("Önce fotoğraf seçin", "Select photos first"));
        }
        let Some(dir) = shell::open_dialog(self.hwnd, shell::Pick::Folder) else { return };
        let (q, keep) = (self.ex_q, self.keeps_any(f));
        let look = self.sd.for_batch.clone().map(|p| p.1);
        self.job(tr("Fotoğraflar dönüştürülüyor", "Converting photos"), move |tx, id| {
            let (mut ok, mut pages, mut bad) = (0, 0, vec![]);
            let halt = |ok: usize| trf!("Durduruldu, {ok} dosya dönüştürülmüştü", "Stopped; {ok} files had been converted");
            for (i, p) in v.iter().enumerate() {
                tx.send(Msg::Progress(id, i as f32 / v.len() as f32));
                if stopped() {
                    return Err(halt(ok));
                }
                match convert_file(p, &dir, f, q, max, keep, look.as_ref(), &|x| tx.send(Msg::Progress(id, (i as f32 + x) / v.len() as f32))) {
                    Ok(n) => {
                        ok += 1;
                        pages += n;
                    }
                    Err(e) if e == crate::guvenli::STOPPED => {}
                    Err(_) => bad.push(file_name(p)),
                }
            }
            if stopped() {
                return Err(halt(ok));
            }
            if ok == 0 {
                return Err(tr("Hiçbir fotoğraf dönüştürülemedi", "No photos could be converted").into());
            }
            let note = if bad.is_empty() { String::new() } else { trf!(", {} dosya çevrilemedi ({}…)", ", {} files couldn't be converted ({}…)", bad.len(), bad[0]) };
            let all = if pages > ok { trf!(", toplam {pages} sayfa", ", {pages} pages in total") } else { String::new() };
            Ok((trf!("{ok} dosya dönüştürüldü{all}{note}", "{ok} files converted{all}{note}"), Some(dir)))
        });
    }

    // ---------------------------------------------------------------- yazdırma
    pub fn print(&mut self) {
        let Some(it) = self.item().cloned() else { return };
        let doc = self.doc();
        // Katmanlı ve çok boyutlu dosyalarda (PSD, ICO) yalnızca ekrandaki basılır.
        let tiff = matches!(ext_of(&it.path).as_str(), "tif" | "tiff");
        // Belgede her sayfa kendi çizimi ve örtüsüyle basılır; diğerlerinde bir yeri örtülmüşse yalnız ekrandaki basılır.
        let looks = self.page_looks();
        let pages = if !doc && self.look.hides() { 1 } else if doc { self.pages() } else if tiff { self.cur().map_or(1, |c| c.info.pages.max(1)) } else { 1 };
        let Some(rec) = self.recipe() else { return self.oops(tr("Görüntü henüz hazır değil", "The image isn't ready yet")) };
        let Some(p) = crate::yazdir::choose(self.hwnd, pages) else { return };
        self.job(tr("Yazdırılıyor", "Printing"), move |tx, id| {
            let one = |i: u32, px: u32| {
                if pages == 1 {
                    return rec();
                }
                let o = decode(&Req { page: i, svg_px: if doc { px } else { 0 }, ..Req::full(&it.path) })?;
                let q = own_pix(o.pix);
                match looks.get(&i) {
                    Some(l) => crate::studyo::finish(q, l, (0, false, false)),
                    None => Ok(q),
                }
            };
            crate::yazdir::run(&p, &it.title, one, |f| tx.send(Msg::Progress(id, f)))?;
            let n = p.to + 1 - p.from;
            Ok((if n == 1 { tr("Yazıcıya gönderildi", "Sent to the printer").into() } else { trf!("{n} sayfa yazıcıya gönderildi", "{n} pages sent to the printer") }, None))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_survive_two_windows() {
        let d = std::env::temp_dir().join(format!("better-puan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut a, mut b) = (Rates::load(&d), Rates::load(&d));
        a.edit(|m| drop(m.insert("C:\\ç ğ\\bir.jpg".into(), 5))).unwrap();
        b.edit(|m| drop(m.insert("C:\\iki.jpg".into(), 2))).unwrap();
        let c = Rates::load(&d);
        assert_eq!((c.get(Path::new("C:\\ç ğ\\bir.jpg")), c.get(Path::new("C:\\iki.jpg")), c.get(Path::new("yok"))), (5, 2, 0));
        // Dosya bir an okunamıyorsa eski puanlar boş sayılıp ezilmez.
        crate::guvenli::unreadable(&d.join("puanlar.tsv"), || assert!(b.edit(|m| drop(m.insert("C:\\uc.jpg".into(), 1))).is_err()));
        assert_eq!((Rates::load(&d).m.len(), b.m.len()), (2, 2));
        a.edit(|m| drop(m.insert("C:\\iki.jpg".into(), 0))).unwrap();
        assert_eq!(Rates::load(&d).m.len(), 1);
        assert_eq!(stars(3), "★★★☆☆");
        std::fs::remove_dir_all(d).unwrap();
    }
}
