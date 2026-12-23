//! Medya merkezi: salon ekranına uygun ana sayfa ve klasör/liste ızgarası.
//! Fare, klavye ve oyun koluyla aynı odak mantığı kullanılır.
use crate::dil::{late, tr};
use crate::trf;
use crate::album::Al;
use crate::app::*;
use crate::formats::Kind;
use crate::gfx::*;
use crate::icons;
use crate::items::*;
use crate::library::{by_folder, Library};
use crate::loader::hash;
use crate::ui::ease;
use crate::util::*;
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

pub const TABS: [&str; 6] = ["Ana Sayfa", "Videolar", "Fotoğraflar", "Müzik", "TV ve Listeler", "Ayarlar"];

#[derive(Clone)]
pub enum Go {
    Item(usize),
    All,
    /// Etiketlerden derlenen şarkılar; `true` ise hemen çalar, değilse ızgarada açar.
    Songs(Vec<Item>, bool),
    List(String),
    Do(Act),
}
pub struct Card {
    pub title: String,
    pub sub: String,
    pub thumb: String,
    pub icon: &'static str,
    pub kind: Kind,
    pub prog: f32,
    pub go: Go,
}
pub struct Row {
    pub title: String,
    pub items: Vec<Item>,
    pub cards: Vec<Card>,
    pub aspect: f32,
    /// Sayfanın başındaki büyük kart; içindekiler sırayla gösterilir.
    hero: bool,
    x: f32,
}
#[derive(Default)]
pub struct Home {
    pub lib: Library,
    pub scanned: bool,
    pub scanning: bool,
    /// Süren klasör taramasını durdurur.
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub tab: usize,
    pub rows: Vec<Row>,
    pub focus: (usize, usize),
    pub on_tabs: bool,
    pub sy: f32,
    hero: (String, String, f32),
    pub keyed: bool,
    /// Tarama sürerken klasör listesi değişti: bitince yeniden taranır.
    pub again: bool,
    // ayarlar sayfası: kart boyları, denetimler (sayfa koordinatında), son fare yeri, silme onayı
    pub set_h: Vec<f32>,
    pub ctl: Vec<(R, Act)>,
    pub set_m: (f32, f32),
    pub sure: bool,
    // ızgara
    pub sel: usize,
    pub reveal: bool,
    pub search_on: bool,
    pub query: Field,
    pub dirty: bool,
    pub group: usize,
    pub groups: Vec<(String, usize)>,
    pub vis: Vec<usize>,
    pub sels: std::collections::HashSet<std::path::PathBuf>,
    pub anchor: usize,
    /// Puan süzgeci: en az bu kadar yıldız.
    pub stars: u8,
    pub by: f32,
    pub tby: f32,
    gy: f32,
    cols: usize,
    pub max_by: f32,
    /// Izgaranın satırları; süzgeç ya da sütun sayısı değişince yeniden dizilir.
    lay: Vec<Line>,
    lay_for: (usize, u32),
}
/// Izgara satırı: ya bir bölüm başlığı ya da `vis` içindeki `at..at+n` karoları.
struct Line {
    y: f32,
    at: usize,
    n: usize,
    head: Option<i64>,
}
const HEAD: f32 = 44.0;
/// Bölüm anahtarı değiştikçe araya başlık girer.
fn lines(n: usize, cols: usize, rh: f32, key: impl Fn(usize) -> Option<i64>) -> Vec<Line> {
    let (mut v, mut y, mut i): (Vec<Line>, f32, usize) = (vec![], 0.0, 0);
    let mut was = None;
    while i < n {
        let k = key(i);
        if k.is_some() && k != was {
            v.push(Line { y, at: i, n: 0, head: k });
            y += HEAD;
            was = k;
        }
        let m = (i + 1..n.min(i + cols)).find(|j| key(*j) != k).unwrap_or(n.min(i + cols)) - i;
        v.push(Line { y, at: i, n: m, head: None });
        y += rh;
        i += m;
    }
    v
}
impl Home {
    /// Komutların uygulanacağı öğelerin sırası: görünen seçililer, seçim yoksa üzerinde durulan. Süzgecin gizlediği bir dosya hiç girmez.
    pub fn chosen(&self, items: &[Item]) -> Vec<usize> {
        let one = self.sels.is_empty();
        self.vis.iter().copied().filter(|i| if one { *i == self.sel } else { items.get(*i).is_some_and(|x| self.sels.contains(&x.path)) }).collect()
    }
    /// Grup, puan süzgeci ya da arama değişince ekrandan kalkan dosyaların seçimi de kalkar.
    fn drop_unseen(&mut self, items: &[Item]) {
        if !self.sels.is_empty() {
            let seen: std::collections::HashSet<&std::path::PathBuf> = self.vis.iter().map(|i| &items[*i].path).collect();
            self.sels.retain(|p| seen.contains(p));
        }
    }
    pub fn reset_browse(&mut self) {
        self.group = 0;
        self.query = Field::default();
        self.search_on = false;
        self.dirty = true;
        self.reveal = true;
        self.sel = 0;
        self.sels.clear();
        self.anchor = 0;
        self.stars = 0;
        self.gy = 0.0;
        self.by = 0.0;
        self.tby = 0.0;
    }
}
fn when(t: SystemTime) -> String {
    let d = SystemTime::now().duration_since(t).map(|d| d.as_secs() / 86400).unwrap_or(0);
    match d {
        0 => tr("Bugün", "Today").into(),
        1 => tr("Dün", "Yesterday").into(),
        2..=30 => trf!("{d} gün önce", "{d} days ago"),
        _ => fmt_date(t).rsplit_once(' ').map(|x| x.0.to_string()).unwrap_or_default(),
    }
}

impl App {
    fn seen_part(&self, key: &str) -> f32 {
        self.store.seen.get(key).filter(|s| s.1 > 0.0).map_or(0.0, |s| (s.0 / s.1) as f32)
    }
    fn item_card(&self, i: usize, it: &Item) -> Card {
        let sub = if it.url {
            if it.group.is_empty() { tr("Ağ yayını", "Network stream").into() } else { it.group.clone() }
        } else if it.kind == Kind::Audio {
            it.group.clone()
        } else {
            when(it.time)
        };
        let tag = self.mu.tags.get(&it.path).filter(|b| !b.title.is_empty());
        Card {
            title: tag.map_or(it.title.clone(), |b| b.title.clone()),
            sub: tag.map(|b| b.artist.clone()).filter(|a| !a.is_empty()).unwrap_or(sub),
            thumb: if it.url { it.logo.clone() } else { it.key() },
            icon: "",
            kind: it.kind,
            prog: self.seen_part(&it.key()),
            go: Go::Item(i),
        }
    }
    fn item_row(&self, title: &str, items: Vec<Item>, aspect: f32, max: usize) -> Option<Row> {
        if items.is_empty() {
            return None;
        }
        let mut cards: Vec<Card> = items.iter().take(max).enumerate().map(|(i, it)| self.item_card(i, it)).collect();
        if items.len() > 4 {
            cards.push(Card { title: tr("Tümünü göster", "Show all").into(), sub: trf!("{} öğe", "{} items", items.len()), thumb: String::new(), icon: icons::GRID, kind: Kind::Unknown, prog: 0.0, go: Go::All });
        }
        Some(Row { title: title.into(), items, cards, aspect, hero: false, x: 0.0 })
    }
    /// Etiketlere göre albüm ya da sanatçı sırası; kart, içindeki şarkıları açar.
    fn group_row(&self, title: &str, albums: bool) -> Option<Row> {
        let mut order: Vec<(String, String)> = vec![];
        let mut m: std::collections::HashMap<(String, String), Vec<&Item>> = Default::default();
        for i in &self.home.lib.music {
            let Some(b) = self.mu.tags.get(&i.path) else { continue };
            let k = if albums { (b.album.clone(), b.by.clone()) } else { (b.by.clone(), String::new()) };
            if k.0.is_empty() {
                continue;
            }
            if !m.contains_key(&k) {
                order.push(k.clone());
            }
            m.entry(k).or_default().push(i);
        }
        let mut cards = vec![];
        for k in order {
            let mut v = m.remove(&k).unwrap();
            if v.len() < 2 {
                continue; // tek şarkılar klasör sıralarında zaten görünür
            }
            let t = |i: &Item| &self.mu.tags[&i.path];
            v.sort_by(|a, b| (&t(a).album, t(a).disc, t(a).no).cmp(&(&t(b).album, t(b).disc, t(b).no)).then_with(|| crate::items::natural(&a.path, &b.path)));
            let n = trf!("{} şarkı", "{} songs", v.len());
            cards.push(Card {
                sub: if k.1.is_empty() { n } else { format!("{}  ·  {n}", k.1) },
                title: k.0,
                thumb: v[0].key(),
                icon: "",
                kind: Kind::Audio,
                prog: 0.0,
                go: Go::Songs(v.into_iter().cloned().collect(), albums),
            });
        }
        (!cards.is_empty()).then(|| Row { title: title.into(), items: vec![], cards, aspect: 1.0, hero: false, x: 0.0 })
    }
    fn list_row(&self, title: &str, v: Vec<(String, String)>, add: bool) -> Row {
        let mut cards: Vec<Card> = v
            .into_iter()
            .map(|(n, s)| Card {
                title: n,
                sub: if is_url(&s) { Item::from_url(&s).title } else { file_name(Path::new(&s)) },
                thumb: String::new(),
                icon: icons::TV,
                kind: Kind::Playlist,
                prog: 0.0,
                go: Go::List(s),
            })
            .collect();
        if add {
            cards.push(Card { title: tr("Adres ekle", "Add address").into(), sub: "M3U, HLS, RTSP…".into(), thumb: String::new(), icon: icons::PLUS, kind: Kind::Unknown, prog: 0.0, go: Go::Do(Act::OpenUrl) });
            cards.push(Card { title: tr("Dosyadan aç", "Open from file").into(), sub: "M3U8, PLS, XSPF".into(), thumb: String::new(), icon: icons::OPEN, kind: Kind::Unknown, prog: 0.0, go: Go::Do(Act::Open) });
        }
        Row { title: title.into(), items: vec![], cards, aspect: 16.0 / 9.0, hero: false, x: 0.0 }
    }
    pub fn build_rows(&mut self) {
        let (w, p, m) = (16.0 / 9.0, 4.0 / 3.0, 1.0);
        let head = |v: &[Item], n: usize| v.iter().take(n).cloned().collect::<Vec<_>>();
        let l = &self.home.lib;
        let mut rows: Vec<Option<Row>> = vec![];
        let folders = |v: &[Item], a: f32| by_folder(v).into_iter().take(60).map(|(n, v)| self.item_row(&n, v, a, 40)).collect::<Vec<_>>();
        match self.home.tab {
            0 => {
                rows.push(self.item_row(tr("İzlemeye devam et", "Continue watching"), self.store.continuing(), w, 20));
                rows.push(self.item_row(tr("Son videolar", "Recent videos"), head(&l.videos, 60), w, 24));
                rows.push(self.item_row(tr("Son fotoğraflar", "Recent photos"), head(&l.photos, 200), p, 30));
                rows.push(self.item_row(tr("Belgeler", "Documents"), head(&l.docs, 100), 3.0 / 4.0, 24));
                rows.push(self.item_row(tr("Müzik", "Music"), head(&l.music, 100), m, 24));
                rows.push(self.item_row(tr("Son açılan yayınlar", "Recently opened streams"), self.store.recent_streams(), w, 20));
                rows.push(Some(self.list_row(tr("TV ve listeler", "TV and lists"), self.store.lists.clone(), true)));
            }
            1 => {
                rows.push(self.item_row(tr("İzlemeye devam et", "Continue watching"), self.store.continuing(), w, 20));
                rows.extend(folders(&l.videos, w));
            }
            2 => {
                rows.push(Some(Row { title: tr("Albümler ve zaman çizelgesi", "Albums and timeline").into(), items: vec![], cards: self.shelf_row(), aspect: p, hero: false, x: 0.0 }));
                rows.extend(folders(&l.photos, p))
            }
            3 => {
                rows.push(self.item_row(tr("Son eklenenler", "Recently added"), head(&l.music, 100), m, 24));
                rows.push(self.group_row(tr("Albümler", "Albums"), true));
                rows.push(self.group_row(tr("Sanatçılar", "Artists"), false));
                rows.extend(folders(&l.music, m))
            }
            crate::ayar::TAB => {}
            _ => {
                rows.push(Some(self.list_row(tr("Listelerim", "My lists"), self.store.lists.clone(), true)));
                rows.push(self.item_row(tr("Son açılan yayınlar", "Recently opened streams"), self.store.recent_streams(), w, 20));
                if !l.lists.is_empty() {
                    let v = l.lists.iter().map(|i| (i.title.clone(), i.key())).collect();
                    rows.push(Some(self.list_row(tr("Bilgisayardaki listeler", "Lists on this computer"), v, false)));
                }
            }
        }
        let mut rows: Vec<Row> = rows.into_iter().flatten().collect();
        // Öne çıkanlar: yarım kalan film, en yeni videolar ve fotoğraflar.
        let mut top: Vec<Item> = match self.home.tab {
            0 => self.store.continuing().into_iter().filter(|i| !i.url).take(1).chain(head(&l.videos, 2)).chain(head(&l.photos, 3)).collect(),
            1 => head(&l.videos, 5),
            2 => head(&l.photos, 5),
            _ => vec![],
        };
        let mut seen = std::collections::HashSet::new();
        top.retain(|i| seen.insert(i.key()));
        if let Some(mut r) = self.item_row(tr("Öne çıkanlar", "Featured"), top, w, 5) {
            r.cards.retain(|c| matches!(c.go, Go::Item(_)));
            r.hero = true;
            rows.insert(0, r);
        }
        for r in &mut rows {
            if let Some(o) = self.home.rows.iter().find(|o| o.title == r.title) {
                r.x = o.x;
            }
        }
        self.home.rows = rows;
        self.clamp_focus();
    }
    fn clamp_focus(&mut self) {
        let h = &mut self.home;
        h.focus.0 = h.focus.0.min(h.rows.len().saturating_sub(1));
        h.focus.1 = h.focus.1.min(h.rows.get(h.focus.0).map_or(0, |r| r.cards.len().saturating_sub(1)));
    }
    pub fn focus_card(&self) -> Option<&Card> {
        self.home.rows.get(self.home.focus.0)?.cards.get(self.home.focus.1)
    }
    pub fn open_card(&mut self, r: usize, c: usize) {
        self.home.focus = (r, c);
        let Some(row) = self.home.rows.get(r) else { return };
        let Some(card) = row.cards.get(c) else { return };
        match card.go.clone() {
            Go::Item(i) => {
                let (v, n) = (row.items.clone(), row.title.clone());
                self.play_items(v, i, n)
            }
            Go::All => {
                let (v, n) = (row.items.clone(), row.title.clone());
                self.browse_list(v, n)
            }
            Go::Songs(v, true) => {
                let n = card.title.clone();
                self.play_items(v, 0, n)
            }
            Go::Songs(v, false) => {
                let n = card.title.clone();
                self.browse_list(v, n)
            }
            Go::List(s) => self.open_list(&s),
            Go::Do(a) => self.act(a),
        }
    }
    /// Odaktaki kartı geçmişten ya da kayıtlı listelerden çıkarır; dosyaya dokunmaz.
    pub fn forget(&mut self) {
        let Some((go, title, item)) = self.focus_card().map(|c| {
            let it = if let Go::Item(i) = &c.go { self.home.rows[self.home.focus.0].items.get(*i).map(|i| i.key()) } else { None };
            (c.go.clone(), c.title.clone(), it)
        }) else {
            return;
        };
        match (go, item) {
            (Go::List(s), _) => drop(self.store.remove_list(&s)),
            (_, Some(k)) if self.store.seen.contains_key(&k) => {
                let _ = self.store.forget(&k);
            }
            _ => return,
        }
        self.build_rows();
        self.say(trf!("{title} listeden çıkarıldı", "{title} removed from the list"));
    }
    pub fn can_forget(&self) -> bool {
        self.focus_card().is_some_and(|c| match &c.go {
            Go::List(s) => self.store.lists.iter().any(|l| &l.1 == s),
            Go::Item(i) => self.home.rows[self.home.focus.0].items.get(*i).is_some_and(|i| self.store.seen.contains_key(&i.key())),
            _ => false,
        })
    }

    // ---------------------------------------------------------------- ana sayfa
    pub fn paint_home(&mut self) {
        let (w, h) = self.g.size();
        let dt = self.dt;
        // Odaktaki kartın bulanık görüntüsü tüm pencereyi boyar.
        let want = self.focus_card().map(|c| c.thumb.clone()).unwrap_or_default();
        if want != self.home.hero.1 && matches!(self.thumbs.get(&want), Some(Thumb::Ok(..))) {
            let old = std::mem::replace(&mut self.home.hero.1, want);
            self.home.hero.0 = old;
            self.home.hero.2 = 0.0;
        }
        let mut a = self.home.hero.2;
        if ease(&mut a, 1.0, dt, 6.0) {
            self.busy = true;
        }
        self.home.hero.2 = a;
        // Ayarlar sayfasının zemini nötr kalır; geçişte resim yumuşakça silinir.
        let calm = self.home.tab == crate::ayar::TAB;
        let id = hash(&"sakin zemin");
        let v = self.fx.entry(id).or_insert(calm as u8 as f32);
        if ease(v, calm as u8 as f32, dt, 9.0) {
            self.busy = true;
        }
        let show = 1.0 - *v;
        self.g.soft = true;
        // Boşken beyaz (koyu temada kömür) zemin üstünde soluk renk lekeleri; cam bunları alıp yumuşatır.
        let dark = self.g.theme.dark;
        self.g.begin_scene(Some(if dark { C::hex(0x1a1a1c) } else { C::hex(0xf7f8fb) }));
        let full = r(0.0, 0.0, w, h);
        let m = w.max(h);
        for (x, y, q, c) in [(0.04, 0.10, 0.20, 0x9cc8ffu32), (0.52, 0.02, 0.17, 0xe2ccff), (0.97, 0.22, 0.20, 0xffc9de), (0.80, 0.96, 0.22, 0xffe0bd), (0.22, 0.98, 0.20, 0xbdeee2)] {
            self.g.circle(w * x, h * y, m * q, C::hex(c).a(if dark { 0.10 } else { 0.70 }));
        }
        for (k, o) in [(self.home.hero.0.clone(), (1.0 - a) * show), (self.home.hero.1.clone(), a * show)] {
            if let (Some(Thumb::Ok(i, _)), true) = (self.thumbs.get(&k), o > 0.01) {
                self.g.cover(i, full, 0.0, if dark { 0.85 } else { 0.40 } * o);
            }
        }
        self.g.begin_ui();
        self.g.soft = false;
        if self.g.theme.hc {
            let c = self.g.theme.canvas;
            self.g.rect(full, c);
        } else if dark {
            self.g.fade_v(full, BLACK.a(0.26), BLACK.a(0.55));
        } else {
            self.g.fade_v(full, WHITE.a(0.42), WHITE.a(0.62));
        }
        self.hot(full, Act::Canvas, "");
        self.hot(r(0.0, 0.0, w, 56.0), Act::Caption, "");

        let u = (h / 860.0).clamp(0.84, 1.5);
        let hu = u.clamp(1.0, 1.3);
        let wide = w > 820.0;
        let side = if wide { 206.0 * hu } else { 64.0 };
        let left = side + 12.0 + 26.0;
        let pad = 26.0;
        let top = 60.0 * hu;
        let ch = 138.0 * u;
        let rh = ch + 94.0 * u;
        let vw = w - left - pad;
        let hh = (vw * 0.36).clamp(170.0, ((h - top) * 0.58).max(171.0));
        if self.home.tab == crate::ayar::TAB {
            self.paint_settings(left, top, vw, side);
            return self.home_frame(left, vw, w, h, side, wide, hu);
        }
        let hs: Vec<f32> = self.home.rows.iter().map(|r| if r.hero { hh + 30.0 * u } else { rh }).collect();
        let ys: Vec<f32> = hs
            .iter()
            .scan(0.0, |s, h| {
                let y = *s;
                *s += h;
                Some(y)
            })
            .collect();
        let total = hs.iter().sum::<f32>() + 14.0;
        let view = h - top;
        let max = (total - view).max(0.0);
        let f = self.home.focus.0;
        if self.home.keyed && f < hs.len() {
            let (y, hf) = (ys[f], hs[f]);
            let t = self.home.tby;
            self.home.tby = if y < t + 1.0 { y } else if y + hf > t + view { y + hf - view + 14.0 } else { t };
        }
        self.home.max_by = max;
        self.home.tby = self.home.tby.clamp(0.0, max);
        let to = self.home.tby;
        if ease(&mut self.home.sy, to, dt, 14.0) {
            self.busy = true;
        }
        let n0 = self.hot.len();
        self.g.clip(r(side + 12.0, top, w - side - 12.0, view));
        let moved = self.moved.elapsed().as_millis() < 120 && self.inside;
        for ri in 0..hs.len() {
            let y = top + ys[ri] - self.home.sy;
            if y > h || y + hs[ri] < top {
                continue;
            }
            if self.home.rows[ri].hero {
                self.feature(ri, r(left, y + 4.0, vw, hh), u, moved);
                continue;
            }
            let title = self.home.rows[ri].title.clone();
            self.g.text(&title, r(left, y, vw, 28.0 * u), Ts::new(17.0 * u, 700), self.ink(0.95));
            let cw = ch * self.home.rows[ri].aspect;
            let gap = 16.0 * u;
            let len = self.home.rows[ri].cards.len();
            let content = len as f32 * (cw + gap) - gap;
            let fx = (self.home.focus.1 as f32 * (cw + gap)).min(content);
            let row = &mut self.home.rows[ri];
            let mut tx = row.x;
            if ri == self.home.focus.0 && self.home.keyed {
                if fx < tx {
                    tx = fx;
                } else if fx + cw > tx + vw {
                    tx = fx + cw - vw;
                }
            }
            tx = tx.clamp(0.0, (content - vw).max(0.0));
            if ease(&mut row.x, tx, dt, 14.0) {
                self.busy = true;
            }
            let x0 = left - self.home.rows[ri].x;
            let lo = (((side - x0) / (cw + gap)).floor().max(0.0) as usize).min(len);
            let hi = (((w - x0) / (cw + gap)).ceil().max(0.0) as usize + 1).min(len);
            // Odaktaki kart büyüdüğü için en son çizilir.
            let f = self.home.focus;
            let order = (lo..hi).filter(|c| (ri, *c) != f).chain((ri == f.0 && f.1 >= lo && f.1 < hi).then_some(f.1));
            for ci in order.collect::<Vec<_>>() {
                let c = r(x0 + ci as f32 * (cw + gap), y + 38.0 * u, cw, ch);
                self.card(ri, ci, c, u, moved);
            }
        }
        self.g.unclip();
        for q in &mut self.hot[n0..] {
            let (t, l) = (q.r.y.max(top), q.r.x.max(side + 12.0));
            q.r.h = (q.r.bottom() - t).max(0.0);
            q.r.y = t;
            q.r.w = (q.r.right() - l).max(0.0);
            q.r.x = l;
        }
        let lib = &self.home.lib;
        let empty = lib.videos.is_empty() && lib.photos.is_empty() && lib.docs.is_empty() && lib.music.is_empty();
        if hs.is_empty() || empty && self.home.tab == 0 && hs.len() < 2 {
            self.home_empty(left, vw, h);
        }
        self.home_frame(left, vw, w, h, side, wide, hu);
    }
    /// Kenar çubuğu, sayfa başlığı ve saat.
    #[allow(clippy::too_many_arguments)]
    fn home_frame(&mut self, left: f32, vw: f32, w: f32, h: f32, side: f32, wide: bool, hu: f32) {
        self.home_side(h, side, wide, hu);
        let t = Ts::new(24.0 * hu, 700);
        self.g.text(late(TABS[self.home.tab]), r(left, 12.0 * hu, vw * 0.6, 38.0 * hu), t, self.ink(0.97));
        let now = fmt_date(SystemTime::now());
        let clock = now.rsplit(' ').next().unwrap_or("").to_string();
        let ri = if self.mac() { 26.0 } else { self.insets().1 };
        self.g.text(&clock, if self.mac() { r(w - ri - 100.0 * hu, 12.0 * hu, 100.0 * hu, 38.0 * hu) } else { r(w - ri - 110.0 * hu, 7.0, 100.0 * hu, 38.0) }, Ts::new(19.0 * hu, 600).r(), self.ink(0.92));
    }
    /// Sayfa zeminindeki yazı rengi: açık temada siyah, koyuda beyaz.
    fn ink(&self, a: f32) -> C {
        if self.g.theme.hc { self.g.theme.text.fade(if a < 0.5 { a } else { 1.0 }) } else if self.g.theme.dark { WHITE.a(a) } else { BLACK.a(a * 0.9) }
    }
    /// Odak halkası: beyaz zeminde de seçilsin diye açık temada vurgu rengi.
    pub fn halo(&self, a: f32) -> C {
        if self.g.theme.dark && !self.g.theme.hc { WHITE.a(a) } else { self.g.theme.accent.fade(a) }
    }
    fn home_empty(&mut self, left: f32, vw: f32, h: f32) {
        let scan = self.home.scanning && !self.home.scanned;
        let bw = 470f32.min(vw);
        let a = r(left + (vw - bw) / 2.0, if self.home.rows.is_empty() { (h - 172.0) / 2.0 + 40.0 } else { h * 0.56 }, bw, 172.0);
        if self.home.rows.is_empty() {
            let s = 104.0;
            self.thumb_key(crate::ui::LOGO, Kind::Unknown, r(a.cx() - s / 2.0, a.y - s - 26.0, s, s), 0.0, 1.0, false);
        }
        self.g.panel(a, 24.0, 1.0, true);
        let (t, s) = if scan { (tr("Kitaplık hazırlanıyor", "Preparing your library"), tr("Resimler, Videolar ve Müzik klasörleriniz okunuyor.", "Reading your Pictures, Videos and Music folders.")) } else { (tr("Burada henüz bir şey yok", "Nothing here yet"), tr("Dosya açın, kitaplığa klasör ekleyin ya da dosyaları buraya sürükleyin.", "Open a file, add a folder to the library, or drag files here.")) };
        self.g.text(t, r(a.x, a.y + 26.0, a.w, 28.0), Ts::new(19.0, 700).c(), self.ink(0.95));
        self.g.text(s, r(a.x + 20.0, a.y + 58.0, a.w - 40.0, 40.0), Ts::new(13.0, 400).c().wrap(), self.ink(0.68));
        if scan {
            self.spinner(a.cx(), a.y + 126.0, 13.0);
        } else {
            self.pill(r(a.cx() - 156.0, a.y + 112.0, 150.0, 38.0), icons::OPEN, tr("Dosya aç", "Open file"), Act::Open, true, 1.0);
            self.pill(r(a.cx() + 6.0, a.y + 112.0, 150.0, 38.0), icons::FOLDER_ADD, tr("Klasör ekle", "Add folder"), Act::AddFolder, false, 1.0);
        }
    }
    /// Hap biçimli düğme: birincil olan beyaz, diğeri cam.
    fn pill(&mut self, a: R, icon: &'static str, label: &str, act: Act, strong: bool, k: f32) {
        // Öne çıkan kartta düğme resmin üstündedir ve beyaz kalır.
        let blue = strong && !self.g.theme.dark && !matches!(act, Act::Card(..));
        let hv = self.hov(a, &act).min(1.0);
        let q = a.h / 2.0;
        if strong {
            let c = if blue { self.g.theme.accent } else { WHITE };
            self.g.round(a, q, c.fade((0.90 + 0.10 * hv) * k));
        } else {
            let c = if self.g.theme.dark { WHITE.a((0.16 + 0.10 * hv) * k) } else { BLACK.a((0.06 + 0.05 * hv) * k) };
            self.g.round(a, q, c);
            self.g.edge(a, q, k);
        }
        let c = if strong && !blue { BLACK.a(0.88 * k) } else if strong { WHITE.a(k) } else { self.ink(0.96 * k) };
        let st = Ts::new(a.h * 0.36, 600);
        let tw = self.g.measure(label, st, 400.0).0;
        let x = a.cx() - (tw + a.h * 0.58) / 2.0;
        self.g.text(icon, r(x - 2.0, a.y, a.h * 0.5, a.h), Ts::fill(a.h * 0.44), c);
        self.g.text(label, r(x + a.h * 0.58, a.y, tw + 4.0, a.h), st, c);
        self.hot(a, act, "");
    }
    fn home_side(&mut self, h: f32, side: f32, wide: bool, hu: f32) {
        let a = r(12.0, 12.0, side, h - 24.0);
        self.g.panel(a, 22.0, 1.0, true);
        self.hot(a, Act::Block, "");
        self.hot(r(a.x, a.y, a.w, 44.0), Act::Caption, "");
        const IC: [&str; 6] = [icons::HOUSE, icons::FILM, icons::IMAGE, icons::MUSIC, icons::TV, icons::GEAR];
        if wide && self.mac() {
            self.thumb_key(crate::ui::LOGO, Kind::Unknown, r(a.right() - 92.0 * hu, a.y + 12.0, 20.0 * hu, 20.0 * hu), 0.0, 1.0, false);
            self.g.text("Better", r(a.right() - 68.0 * hu, a.y + 11.0, 62.0 * hu, 22.0 * hu), Ts::new(13.5 * hu, 700), self.ink(0.9));
        }
        if !self.mac() {
            // Sol üst köşe markanın: dar kenar çubuğunda yalnızca logo kalır.
            let z = 28.0 * if wide { hu } else { 1.0 };
            let l = if wide { r(a.x + 16.0, a.y + 14.0, z, z) } else { r(a.cx() - z / 2.0, a.y + 14.0, z, z) };
            self.thumb_key(crate::ui::LOGO, Kind::Unknown, l, 0.0, 1.0, false);
            if wide {
                self.g.text("Better", r(l.right() + 9.0, l.y, 110.0 * hu, l.h), Ts::new(17.0 * hu, 700), self.ink(0.94));
            }
        }
        let mut y = a.y + if wide { 28.0 * hu + 28.0 } else { 54.0 };
        let ih = 38.0 * hu;
        for (i, t) in TABS.iter().map(|t| late(t)).enumerate() {
            let c = r(a.x + 10.0, y, a.w - 20.0, ih);
            let act = Act::HomeTab(i);
            let on = self.home.tab == i;
            let hv = self.hov(c, &act).min(1.0);
            // Seçim yüzeyi sekmeler arasında yumuşakça belirir.
            let id = hash(&("sekme", i));
            let dt = self.dt;
            let v = self.fx.entry(id).or_insert(on as u8 as f32);
            if ease(v, on as u8 as f32, dt, 20.0) {
                self.busy = true;
            }
            let v = *v;
            let sel = if self.g.theme.dark { WHITE.a(0.09 * hv * (1.0 - v) + 0.20 * v) } else { BLACK.a(0.05).mix(WHITE.a(0.88), v).fade((hv + v).min(1.0)) };
            self.g.round(c, 11.0, sel);
            if on {
                self.g.edge(c, 11.0, 0.7 * v);
                if self.home.on_tabs {
                    self.g.ring(c.inset(-2.0), 13.0, self.halo(0.95), 2.0);
                }
            }
            let ix = if wide { r(c.x + 8.0, c.y, 26.0 * hu, c.h) } else { c };
            self.g.text(IC[i], ix, if on { Ts::fill(19.0 * hu) } else { Ts::icon(19.0 * hu) }, self.ink(0.72 + 0.28 * v));
            if wide {
                self.g.text(t, r(ix.right() + 8.0, c.y, c.right() - ix.right() - 14.0, c.h), Ts::new(14.0 * hu, if on { 600 } else { 500 }), self.ink(0.80 + 0.20 * v));
            }
            self.hot(c, act, if wide { "" } else { t });
            y += ih + 3.0;
        }
        // alttaki eylemler
        let v = [
            (icons::OPEN, tr("Dosya aç", "Open file"), Act::Open),
            (icons::GLOBE, tr("Adres ya da liste", "Address or list"), Act::OpenUrl),
            (icons::FOLDER_ADD, tr("Klasör ekle", "Add folder"), Act::AddFolder),
            (if self.full { icons::UNFULL } else { icons::FULL }, tr("Tam ekran", "Full screen"), Act::Full),
        ];
        let eh = 34.0 * hu;
        let y0 = a.bottom() - 12.0 - v.len() as f32 * eh;
        if y0 < y + 10.0 {
            return;
        }
        self.g.rect(r(a.x + 16.0, y0 - 9.0, a.w - 32.0, 1.0), self.ink(0.12));
        for (i, (ic, t, act)) in v.into_iter().enumerate() {
            let c = r(a.x + 10.0, y0 + i as f32 * eh, a.w - 20.0, eh);
            let hv = self.hov(c, &act).min(1.0);
            self.g.round(c, 10.0, self.ink(0.10 * hv));
            let ix = if wide { r(c.x + 8.0, c.y, 26.0 * hu, c.h) } else { c };
            self.g.text(ic, ix, Ts::icon(17.0 * hu), self.ink(0.78));
            if wide {
                self.g.text(t, r(ix.right() + 8.0, c.y, c.right() - ix.right() - 14.0, c.h), Ts::new(13.0 * hu, 500), self.ink(0.78));
            }
            self.hot(c, act, if wide { "" } else { t });
        }
    }
    /// Öne çıkan büyük kart.
    fn feature(&mut self, ri: usize, a: R, u: f32, moved: bool) {
        let n = self.home.rows[ri].cards.len();
        let foc = self.home.focus.0 == ri && !self.home.on_tabs;
        // Odak başka satırdayken son gösterilen öğe kalır.
        let ci = if self.home.focus.0 == ri { self.home.focus.1 } else { self.home.rows[ri].x as usize }.min(n - 1);
        self.home.rows[ri].x = ci as f32;
        let act = Act::Card(ri, ci);
        if moved && !foc && a.has(self.mouse) && self.hover.as_ref() == Some(&act) {
            self.home.focus = (ri, ci);
            self.home.on_tabs = false;
            self.home.keyed = false;
            self.busy = true;
        }
        let c = &self.home.rows[ri].cards[ci];
        let (title, sub, key, kind, prog) = (c.title.clone(), c.sub.clone(), c.thumb.clone(), c.kind, c.prog);
        let id = hash(&("one", ri));
        let dt = self.dt;
        let v = self.fx.entry(id).or_insert(0.0);
        if ease(v, foc as u8 as f32, dt, 16.0) {
            self.busy = true;
        }
        let k = *v;
        let rad = 24.0;
        let sh = if self.g.theme.dark { 1.0 } else { 0.55 };
        self.g.shadow(a, rad, 30.0, (0.30 + 0.15 * k) * sh);
        self.g.round(a, rad, C::hex(0x26262e));
        let big = format!("|{key}");
        self.thumb_key(&key, kind, a, rad, 1.0, true);
        if let Some(Thumb::Ok(..)) = self.thumbs.get(&big) {
            self.thumb_key(&big, kind, a, rad, 1.0, true);
        } else {
            self.want.insert(big);
        }
        self.g.fade_r(a, rad, BLACK.a(0.0), BLACK.a(0.66));
        self.hot(a, act.clone(), "");
        let x = a.x + 28.0;
        let bh = 38.0 * u;
        let by = a.bottom() - bh - 22.0;
        self.g.text(&title, r(x, by - 66.0 * u, a.w - 56.0, 36.0 * u), Ts::new(27.0 * u, 700), WHITE);
        let part = prog > 0.02 && prog < 0.95;
        let s = if part { trf!("{sub}  ·  %{:.0} izlendi", "{sub}  ·  {:.0}% watched", prog * 100.0) } else { sub };
        self.g.text(&s, r(x, by - 31.0 * u, a.w - 56.0, 20.0 * u), Ts::new(13.5 * u, 500), WHITE.a(0.76));
        let label = if kind.is_image() { tr("Görüntüle", "View") } else if part { tr("Devam et", "Resume") } else { tr("Oynat", "Play") };
        self.pill(r(x, by, 136.0 * u, bh), if kind.is_image() { icons::IMAGE } else { icons::PLAY }, label, act, true, 1.0);
        // sayfa noktaları
        if n > 1 {
            let w = n as f32 * 16.0 + 12.0;
            let p = r(a.right() - w - 22.0, by + bh / 2.0 - 11.0, w, 22.0);
            self.g.round(p, 11.0, BLACK.a(0.28));
            self.g.edge(p, 11.0, 0.8);
            for i in 0..n {
                let cx = p.x + 14.0 + i as f32 * 16.0;
                self.g.circle(cx, p.cy(), if i == ci { 4.0 } else { 3.0 }, WHITE.a(if i == ci { 1.0 } else { 0.45 }));
                self.hot(r(cx - 8.0, p.y, 16.0, p.h), Act::Feature(i), "");
            }
        }
        self.g.edge(a, rad, 1.0);
        if k > 0.01 {
            self.g.ring(a.inset(-3.0 * k), rad + 3.0 * k, self.halo(0.92 * k), 2.5);
        }
    }
    fn card(&mut self, ri: usize, ci: usize, c: R, u: f32, moved: bool) {
        let act = Act::Card(ri, ci);
        // Fare gerçekten oynadıysa odak onu izler; klavyeyle gezerken imleç odağı çalmaz.
        if moved && c.has(self.mouse) && self.hover.as_ref() == Some(&act) && self.home.focus != (ri, ci) {
            self.home.focus = (ri, ci);
            self.home.on_tabs = false;
            self.home.keyed = false;
            self.busy = true;
        }
        let foc = self.home.focus == (ri, ci) && !self.home.on_tabs;
        let id = hash(&(self.home.tab, ri, ci, "kart"));
        let dt = self.dt;
        let v = self.fx.entry(id).or_insert(0.0);
        if ease(v, foc as u8 as f32, dt, 18.0) {
            self.busy = true;
        }
        let k = *v;
        let press = if self.press.as_ref() == Some(&act) { 0.02 } else { 0.0 };
        let gr = (0.065 * k - press) / 2.0;
        let a = r(c.x - c.w * gr, c.y - c.h * gr, c.w * (1.0 + gr * 2.0), c.h * (1.0 + gr * 2.0));
        let rad = 16.0 * u;
        let sh = if self.g.theme.dark { 1.0 } else { 0.55 };
        self.g.shadow(a, rad, 12.0 + 16.0 * k, (0.20 + 0.28 * k) * sh);
        let cd = &self.home.rows[ri].cards[ci];
        let (title, sub, thumb, icon, kind, prog) = (cd.title.clone(), cd.sub.clone(), cd.thumb.clone(), cd.icon, cd.kind, cd.prog);
        if thumb.is_empty() {
            // Cam kart ve ortasında uygulama simgesi gibi renkli bir karo
            self.g.panel(a, rad, 1.0, false);
            let hues = [(0x5e8bff, 0x3a5bff), (0xb86bff, 0x7d3cff), (0xff6fa3, 0xff2d6f), (0x4cd9a0, 0x12a874), (0xffb04c, 0xff7a1a), (0x4fd0ff, 0x1693f0)];
            let q = if kind == Kind::Playlist { hues[hash(&title) as usize % hues.len()] } else if kind == Kind::Unknown { (0x9a9aa6, 0x6b6b78) } else { hues[5] };
            let t = 54.0 * u;
            let s = r(a.cx() - t / 2.0, a.cy() - t / 2.0, t, t);
            self.g.shadow(s, t * 0.27, 10.0, 0.25);
            self.g.fade_r(s, t * 0.27, C::hex(q.0), C::hex(q.1));
            self.g.edge(s, t * 0.27, 1.0);
            self.g.text(if icon.is_empty() { icons::TV } else { icon }, s, Ts::fill(28.0 * u), WHITE);
        } else {
            let c = if self.g.theme.dark { C::hex(0x2a2a2f).a(0.7) } else { WHITE.a(0.6) };
            self.g.round(a, rad, c);
            self.thumb_key(&thumb, kind, a, rad, 1.0, true);
            self.g.edge(a, rad, 0.9);
        }
        if prog > 0.02 && prog < 0.97 {
            let b = r(a.x + 12.0, a.bottom() - 14.0, a.w - 24.0, 4.0);
            self.g.round(b, 2.0, BLACK.a(0.45));
            self.g.round(r(b.x, b.y, b.w * prog, b.h), 2.0, WHITE.a(0.95));
        }
        if k > 0.01 {
            self.g.ring(a.inset(-3.0 * k), rad + 3.0 * k, self.halo(0.96 * k), 2.5);
        }
        let ty = c.bottom() + 7.0 * u + c.h * gr;
        self.g.text(&title, r(c.x + 3.0, ty, c.w - 6.0, 20.0 * u), Ts::new(13.0 * u, 600), self.ink(0.86 + 0.14 * k));
        self.g.text(&sub, r(c.x + 3.0, ty + 18.0 * u, c.w - 6.0, 18.0 * u), Ts::new(11.5 * u, 400), self.ink(0.62));
        self.hot(c, act, "");
    }

    // ---------------------------------------------------------------- ızgara
    pub fn browse_list(&mut self, v: Vec<Item>, name: String) {
        self.load_items(v, 0, Source::List(name));
        self.browse();
    }
    pub fn refilter(&mut self) {
        if !std::mem::take(&mut self.home.dirty) {
            return;
        }
        let hit = self.searcher();
        let time = self.source == Source::Time;
        // Silme ya da taşımadan sonra tek kalan fotoğraf artık benzer değildir.
        let mut left: HashMap<usize, usize> = HashMap::new();
        if self.source == Source::Alike {
            self.items.iter().filter_map(|i| self.alike.at(&i.path)).for_each(|g| *left.entry(g).or_default() += 1);
        }
        let many = |i: usize| self.source != Source::Alike || self.alike.at(&self.items[i].path).is_some_and(|g| left[&g] > 1);
        let mut m: HashMap<&str, usize> = HashMap::new();
        let mut order: Vec<&str> = vec![];
        let list = self.items.iter().any(|i| !i.group.is_empty() && i.url);
        let name = |i: &Item| -> usize { if i.kind.paged() { 3 } else if i.kind.is_image() { 0 } else if i.kind == Kind::Audio { 2 } else { 1 } };
        const KN: [&str; 4] = ["Fotoğraflar", "Videolar", "Müzik", "Belgeler"];
        let gof = |i: &'_ Item| -> String { if list { if i.group.is_empty() { tr("Diğer", "Other").into() } else { i.group.clone() } } else if time { self.month_of(i) } else { late(KN[name(i)]).into() } };
        let gs: Vec<String> = self.items.iter().map(gof).collect();
        for g in &gs {
            *m.entry(g).or_insert_with(|| {
                order.push(g);
                0
            }) += 1;
        }
        let mut groups = vec![(tr("Tümü", "All").to_string(), self.items.len())];
        if order.len() > 1 {
            groups.extend(order.iter().map(|g| (g.to_string(), m[g])));
        }
        if self.home.group >= groups.len() {
            self.home.group = 0;
        }
        let sel = (self.home.group > 0).then(|| groups[self.home.group].0.clone());
        self.home.vis = (0..self.items.len())
            .filter(|i| sel.as_ref().is_none_or(|s| s == &gs[*i]))
            .filter(|i| many(*i))
            .filter(|i| self.home.stars == 0 || self.rates.get(&self.items[*i].path) >= self.home.stars)
            .filter(|i| hit(self, &self.items[*i]))
            .collect();
        self.home.lay.clear();
        self.home.drop_unseen(&self.items);
        self.home.groups = groups;
        if !self.home.vis.contains(&self.home.sel) {
            self.home.sel = self.home.vis.first().copied().unwrap_or(0);
        }
        self.home.reveal = true;
    }
    pub fn paint_browse(&mut self) {
        self.refilter();
        let (w, h) = self.g.size();
        let bg = self.g.theme.canvas;
        // Seçili öğenin rengi zemine hafifçe yayılır; cam yüzeyler bunu alır.
        let lit = !self.g.theme.dark;
        let bg = if lit { C::hex(0xf7f8fb) } else { bg };
        self.g.soft = true;
        self.g.begin_scene(Some(bg));
        if let Some(Thumb::Ok(i, _)) = self.items.get(self.home.sel).and_then(|i| self.thumbs.get(&if i.url { i.logo.clone() } else { i.key() })) {
            self.g.cover(i, r(0.0, 0.0, w, h), 0.0, if lit { 0.28 } else { 0.38 });
        }
        self.g.begin_ui();
        self.g.soft = false;
        self.g.rect(r(0.0, 0.0, w, h), bg.a(if lit { 0.62 } else { 0.45 }));
        self.hot(r(0.0, 0.0, w, h), Act::Canvas, "");
        let dt = self.dt;
        let side = if self.home.groups.len() > 1 && w > 620.0 { 218.0 } else { 0.0 };
        let (tc, dc, fl) = (self.g.theme.text, self.g.theme.dim, self.g.theme.fill);
        // ızgara
        let chan = self.items.first().is_some_and(|i| i.url);
        let x0 = side + if side > 0.0 { 32.0 } else { 20.0 };
        let gw = w - x0 - 20.0;
        let gap = 14.0;
        let cols = ((gw + gap) / (if chan { 178.0 } else { 186.0 })).floor().max(1.0) as usize;
        let tw = (gw + gap) / cols as f32 - gap;
        let th = tw * if chan { 0.5625 } else { 0.72 };
        let rh = th + 40.0;
        self.home.cols = cols;
        let n = self.home.vis.len();
        if self.home.lay.is_empty() || self.home.lay_for != (cols, rh.to_bits()) {
            self.home.lay = lines(n, cols, rh, |i| self.section(self.home.vis[i]));
            self.home.lay_for = (cols, rh.to_bits());
        }
        let lay = std::mem::take(&mut self.home.lay);
        let tall = |l: &Line| if l.head.is_some() { HEAD } else { rh };
        let total = lay.last().map_or(0.0, |l| l.y + tall(l));
        let top = TOP + 12.0;
        let view = h - top;
        self.home.max_by = (total + 16.0 - view).max(0.0);
        if std::mem::take(&mut self.home.reveal) {
            if let Some(p) = self.home.vis.binary_search(&self.home.sel).ok() {
                let l = lay.partition_point(|l| l.at <= p) - 1;
                // İlk satıra gelince bölüm başlığı da görünür.
                let up = if l > 0 && lay[l - 1].head.is_some() { HEAD } else { 0.0 };
                let y = lay[l].y;
                let t = self.home.tby;
                self.home.tby = if y - up < t { y - up } else if y + rh > t + view { y + rh - view + 8.0 } else { t };
                if (self.home.tby - self.home.by).abs() > view * 2.0 {
                    self.home.by = self.home.tby.clamp(0.0, self.home.max_by);
                }
            }
        }
        self.home.tby = self.home.tby.clamp(0.0, self.home.max_by);
        let to = self.home.tby;
        if ease(&mut self.home.by, to, dt, 18.0) {
            self.busy = true;
        }
        let by = self.home.by;
        self.g.clip(r(0.0, TOP, w, h - TOP));
        let n0 = self.hot.len();
        let lo = lay.partition_point(|l| l.y + tall(l) < by - 12.0);
        for l in lay[lo..].iter().take_while(|l| l.y < by + view) {
            if let Some(k) = l.head {
                self.section_head(k, r(x0, top + l.y - by, gw, HEAD));
            }
            for c in 0..l.n {
                let i = self.home.vis[l.at + c];
                let a = r(x0 + c as f32 * (tw + gap), top + l.y - by, tw, th);
                let act = Act::Pick(i);
                let hv = self.hov(r(a.x, a.y, a.w, rh - 6.0), &act).min(1.0);
                let sel = self.home.sel == i;
                if chan {
                    let g = fl.mix(self.g.theme.fill2, hv);
                    self.g.round(a, 10.0, g);
                    let (key, kind) = (self.items[i].logo.clone(), self.items[i].kind);
                    self.thumb_key(&key, kind, a.inset(th * 0.16), 0.0, 1.0, false);
                } else {
                    self.thumb(i, a, 9.0, 1.0);
                    if hv > 0.0 {
                        self.g.round(a, 9.0, WHITE.a(0.12 * hv));
                    }
                }
                let it = &self.items[i];
                let (title, kind, key) = (it.title.clone(), it.kind, it.key());
                if kind == Kind::Video && !chan {
                    let b = r(a.x + 8.0, a.bottom() - 28.0, 22.0, 20.0);
                    self.g.round(b, 6.0, BLACK.a(0.55));
                    self.g.text(icons::PLAY, b, Ts::icon(10.0), WHITE);
                }
                let p = self.seen_part(&key);
                if p > 0.02 && p < 0.97 {
                    let b = r(a.x + 8.0, a.bottom() - 8.0, a.w - 16.0, 3.0);
                    self.g.round(b, 1.5, BLACK.a(0.4));
                    self.g.round(r(b.x, b.y, b.w * p, 3.0), 1.5, WHITE);
                }
                if sel {
                    let ac = self.g.theme.accent;
                    self.g.ring(a.inset(-3.5), 12.5, ac, 2.5);
                }
                self.g.text(&title, r(a.x + 2.0, a.bottom() + 6.0, a.w - 4.0, 20.0), Ts::new(12.0, if sel { 600 } else { 400 }).c(), if sel { tc } else { dc });
                self.paint_marks(i, a, hv);
                if self.source == Source::Alike && self.alike.best(&self.items[i].path) {
                    let t = tr("Öneri", "Suggested");
                    let bw = self.g.measure(t, Ts::new(11.5, 600), 200.0).0 + 18.0;
                    let b = r(a.right() - bw - 8.0, a.y + 9.0, bw, 22.0);
                    self.g.round(b, 11.0, C::hex(0x1f8a4c));
                    self.g.text(t, b, Ts::new(11.5, 600).c(), WHITE);
                }
                self.hot(r(a.x, a.y, a.w, rh - 6.0), act, "");
                self.mark_hot(i, a);
            }
        }
        self.home.lay = lay;
        if n == 0 {
            self.g.text(tr("Eşleşen öğe yok", "No matching items"), r(x0, h * 0.45, gw, 28.0), Ts::new(16.0, 600).c(), dc);
        }
        if self.home.max_by > 0.0 {
            let bh = (view * view / (view + self.home.max_by)).max(36.0);
            let y = TOP + 6.0 + (view - bh - 6.0) * (by / self.home.max_by);
            let f = self.g.theme.fill2;
            self.g.round(r(w - 9.0, y, 4.0, bh), 2.0, f);
        }
        // kategoriler
        if side > 0.0 {
            let bx = r(12.0, TOP + 6.0, side, h - TOP - 18.0);
            self.g.panel(bx, 18.0, 1.0, true);
            self.hot(bx, Act::Block, "");
            self.g.clip(bx.inset(1.0));
            let max = (self.home.groups.len() as f32 * 34.0 + 20.0 - bx.h).max(0.0);
            self.home.gy = self.home.gy.clamp(0.0, max);
            for i in 0..self.home.groups.len() {
                let a = r(bx.x + 10.0, bx.y + 10.0 + i as f32 * 34.0 - self.home.gy, side - 20.0, 32.0);
                if a.bottom() < bx.y || a.y > bx.bottom() {
                    continue;
                }
                let (g, c) = self.home.groups[i].clone();
                let act = Act::Group(i);
                let on = self.home.group == i;
                let hv = self.hov(a, &act).min(1.0);
                let ac = self.g.theme.accent;
                self.g.round(a, 10.0, if on { ac } else { fl.fade(hv) });
                let cs = c.to_string();
                let cw = self.g.measure(&cs, Ts::new(11.5, 400), 100.0).0;
                self.g.text(&g, r(a.x + 11.0, a.y, a.w - 30.0 - cw, a.h), Ts::new(13.0, if on { 600 } else { 400 }), if on { self.g.theme.on } else { tc });
                self.g.text(&cs, r(a.x, a.y, a.w - 10.0, a.h), Ts::new(11.5, 400).r(), if on { self.g.theme.on.fade(0.8) } else { dc });
                self.hot(a, act, "");
            }
            self.g.unclip();
        }
        self.g.unclip();
        for q in &mut self.hot[n0..] {
            let t = q.r.y.max(TOP);
            q.r.h = (q.r.bottom() - t).max(0.0);
            q.r.y = t;
        }
        // üst kapsüller
        self.hot(r(0.0, 0.0, w, TOP), Act::Caption, "");
        let (li, ri) = self.insets();
        let mut v: Vec<(&'static str, Act, &'static str, bool)> = vec![];
        if matches!(self.source, Source::Folder(_)) && w > 560.0 {
            v.push((icons::SORT, Act::Menu(Menu::Sort), tr("Sırala", "Sort"), false));
        }
        if self.shelf_key().is_some() {
            v.push((icons::MORE, Act::Menu(Menu::Shelf), if matches!(self.source, Source::Tag(_)) { tr("Etiket seçenekleri", "Tag options") } else { tr("Albüm seçenekleri", "Album options") }, false));
        }
        if !chan && w > 480.0 {
            v.push((icons::FUNNEL, Act::Menu(Menu::Filter), tr("Tarih, makine, etiket ve puana göre süz", "Filter by date, camera, tag and rating"), self.home.stars > 0));
        }
        if !chan && w > 720.0 && self.source != Source::Alike {
            v.push((icons::STACK, Act::Al(Al::Alike), tr("Aynı ve benzer fotoğrafları bul", "Find identical and similar photos"), false));
        }
        if w > 640.0 {
            v.push((icons::SAVE, Act::SaveList, tr("Oynatma listesi olarak kaydet", "Save as playlist"), false));
            v.push((icons::GLOBE, Act::OpenUrl, tr("Adres ya da liste aç", "Open address or list"), false));
        }
        v.push((icons::OPEN, Act::Open, tr("Dosya aç", "Open file"), false));
        let rx = self.capsule(w - ri, v, None, 1.0);
        let sw = 220f32.min(rx - li - 210.0);
        let mut end = rx;
        if sw > 90.0 {
            let a = r(rx - sw - 8.0, 7.0, sw, 38.0);
            self.g.panel(a, 19.0, 1.0, true);
            if self.home.search_on {
                let f = self.home.query.clone();
                self.field(a.inset(3.0), &f, tr("Ara", "Search"), true);
            } else {
                self.g.text(icons::SEARCH, r(a.x + 10.0, a.y, 22.0, a.h), Ts::icon(16.0), dc);
                self.g.text(tr("Ara", "Search"), r(a.x + 38.0, a.y, a.w - 46.0, a.h), Ts::new(13.0, 500), dc);
            }
            self.hot(a, Act::Search, "");
            end = a.x;
        }
        let name = match &self.source {
            Source::Folder(d) => file_name(d),
            Source::List(n) | Source::Album(n) => n.clone(),
            Source::Tag(n) => format!("# {n}"),
            Source::Time => tr("Zaman çizelgesi", "Timeline").into(),
            Source::Alike => tr("Benzer fotoğraflar", "Similar photos").into(),
            Source::None => tr("Dosyalar", "Files").into(),
        };
        let cnt = if n == self.items.len() { trf!("{n} öğe", "{n} items") } else { trf!("{n} / {} öğe", "{n} / {} items", self.items.len()) };
        let (done, all) = self.book.prog;
        let cnt = if self.book.busy() && done < all && !chan { trf!("{cnt}  ·  tarihler okunuyor {done}/{all}", "{cnt}  ·  reading dates {done}/{all}") } else { cnt };
        let tw = self.g.measure(&name, Ts::new(13.0, 600), 600.0).0.max(self.g.measure(&cnt, Ts::new(11.0, 400), 600.0).0);
        let a = r(li, 7.0, (tw + 64.0).min(end - li - 12.0), 38.0);
        self.g.panel(a, 19.0, 1.0, true);
        self.logo_btn(r(a.x + 4.0, a.y + 3.0, 34.0, 32.0), 1.0);
        self.g.text(&name, r(a.x + 44.0, a.y + 4.0, a.w - 56.0, 17.0), Ts::new(13.0, 600), tc);
        self.g.text(&cnt, r(a.x + 44.0, a.y + 20.0, a.w - 56.0, 14.0), Ts::new(11.0, 400), dc);
        self.paint_picked();
    }

    // ---------------------------------------------------------------- girdi
    pub fn home_wheel(&mut self, d: f32, horiz: bool) {
        if self.menu.is_some() {
            return;
        }
        if self.screen == Screen::Browse {
            if self.home.groups.len() > 1 && self.mouse.0 < 230.0 {
                self.home.gy -= d * 80.0;
            } else {
                self.home.tby = (self.home.tby - d * 130.0).clamp(0.0, self.home.max_by);
            }
            return;
        }
        self.home.keyed = false;
        if horiz {
            let u = (self.g.size().1 / 860.0).clamp(0.82, 1.5);
            let i = self.home.focus.0;
            if let Some(r) = self.home.rows.get_mut(i) {
                r.x += d * 180.0 * u;
            }
        } else {
            self.home.tby = (self.home.tby - d * 170.0).clamp(0.0, self.home.max_by);
        }
    }
    pub fn home_key(&mut self, vk: u16) {
        if self.screen == Screen::Browse {
            return self.browse_key(vk);
        }
        self.home.keyed = true;
        let (r, c) = self.home.focus;
        if self.home.tab == crate::ayar::TAB && !self.home.on_tabs && matches!(vk, 0x25..=0x28 | 0x0D | 0x20) {
            return self.settings_key(vk);
        }
        let row_len = |s: &Self, r: usize| s.home.rows.get(r).map_or(0, |r| r.cards.len());
        match vk {
            0x26 | 0x28 if self.home.on_tabs => {
                let n = (self.home.tab as i32 + if vk == 0x28 { 1 } else { -1 }).clamp(0, TABS.len() as i32 - 1);
                self.act(Act::HomeTab(n as usize));
                self.home.on_tabs = true;
            }
            0x27 if self.home.on_tabs => self.home.on_tabs = false,
            0x25 if self.home.on_tabs => {}
            0x25 if c == 0 => self.home.on_tabs = true,
            0x25 => self.home.focus.1 = c - 1,
            0x27 => self.home.focus.1 = (c + 1).min(row_len(self, r).saturating_sub(1)),
            0x26 if r == 0 => {}
            0x26 => self.home.focus = (r - 1, c.min(row_len(self, r - 1).saturating_sub(1))),
            0x28 if r + 1 < self.home.rows.len() => self.home.focus = (r + 1, c.min(row_len(self, r + 1).saturating_sub(1))),
            0x0D | 0x20 if self.home.on_tabs => self.home.on_tabs = false,
            0x0D | 0x20 => self.open_card(r, c),
            0x09 | 0x22 => self.act(Act::HomeTab((self.home.tab + 1) % TABS.len())),
            0x21 => self.act(Act::HomeTab((self.home.tab + TABS.len() - 1) % TABS.len())),
            0x2E => self.forget(),
            0x31..=0x36 => self.act(Act::HomeTab(vk as usize - 0x31)),
            0x46 => self.act(Act::Full),
            _ => {}
        }
    }
    /// Izgarada `d` satır aşağı ya da yukarı, aynı sütun; başlıklar satır sayılmaz.
    fn row_step(&self, at: usize, d: i32) -> i32 {
        let v: Vec<&Line> = self.home.lay.iter().filter(|l| l.n > 0).collect();
        if v.is_empty() {
            return at as i32;
        }
        let l = v.partition_point(|l| l.at <= at).max(1) - 1;
        let to = v[(l as i32 + d).clamp(0, v.len() as i32 - 1) as usize];
        (to.at + (at - v[l].at).min(to.n - 1)) as i32
    }
    fn section_head(&mut self, k: i64, a: R) {
        let (t, sub, tip, act) = self.section_name(k);
        let hv = self.hov(a, &act).min(1.0);
        let (tc, ac) = (self.ink(0.92), self.g.theme.accent);
        let s = Ts::new(15.0, 700);
        let w = self.g.measure(&t, s, a.w).0;
        self.g.text(&t, r(a.x + 2.0, a.y + 8.0, w + 6.0, 28.0), s, tc);
        let mut x = a.x + w + 16.0;
        if !sub.is_empty() {
            let (s, dc) = (Ts::new(12.5, 400), self.ink(0.66));
            let sw = self.g.measure(&sub, s, 2000.0).0.min((a.right() - x - 120.0).max(40.0));
            self.g.text(&sub, r(x, a.y + 9.0, sw + 4.0, 28.0), s, dc);
            x += sw + 16.0;
        }
        // Yan yana açma her zaman görünür; gün seçimi yalnız üstüne gelince.
        let k = if sub.is_empty() { hv } else { 1.0 };
        if k > 0.0 {
            self.g.text(tip, r(x, a.y + 9.0, 140.0, 28.0), Ts::new(12.0, 600), ac.fade(k));
        }
        let tw = self.g.measure(tip, Ts::new(12.0, 600), 200.0).0;
        self.hot(r(a.x, a.y + 6.0, (x - a.x + tw).min(a.w), 32.0), act, "");
    }
    fn browse_key(&mut self, vk: u16) {
        let n = self.home.vis.len() as i32;
        if vk == 0x08 {
            return self.back();
        }
        if n == 0 {
            return;
        }
        let at = self.home.vis.binary_search(&self.home.sel).unwrap_or(0) as i32;
        let to = match vk {
            0x25 => at - 1,
            0x27 => at + 1,
            0x26 => self.row_step(at as usize, -1),
            0x28 => self.row_step(at as usize, 1),
            0x21 => self.row_step(at as usize, -4),
            0x22 => self.row_step(at as usize, 4),
            0x24 => 0,
            0x23 => n - 1,
            0x0D | 0x20 => {
                self.mods = (false, false);
                self.home.sels.clear();
                return self.act(Act::Pick(self.home.sel));
            }
            0x2D => return self.act(Act::Mark(self.home.sel)),
            0x2E => return self.delete(),
            _ => return,
        };
        if to >= 0 && to < n && self.mods.1 {
            if self.home.sels.is_empty() {
                self.home.anchor = self.home.sel;
            }
            self.select(self.home.vis[to as usize], true);
            self.home.reveal = true;
        } else if to >= 0 && to < n {
            self.home.sel = self.home.vis[to as usize];
            self.home.reveal = true;
        }
    }
    /// Oyun kolu: tuşlar bulunulan ekrana göre anlam kazanır.
    pub fn pad(&mut self, b: u32) {
        use crate::pad::*;
        self.moved = std::time::Instant::now();
        if self.menu.is_some() {
            return match b {
                UP => self.menu_key(0x26),
                DOWN => self.menu_key(0x28),
                A => self.menu_key(0x0D),
                B => self.menu = None,
                _ => {}
            };
        }
        let view = self.screen == Screen::View;
        match b {
            B => return self.back(),
            START => return self.act(Act::Full),
            BACK => return self.act(Act::Home),
            _ => {}
        }
        if !view {
            let vk = match b {
                LEFT => 0x25,
                UP => 0x26,
                RIGHT => 0x27,
                DOWN => 0x28,
                A => 0x0D,
                LB => 0x21,
                RB => 0x22,
                _ => return,
            };
            return self.home_key(vk);
        }
        let a = match (b, self.video) {
            (A, true) => Act::Play,
            (LEFT, true) => Act::Skip(-10),
            (RIGHT, true) => Act::Skip(30),
            (UP, true) => return self.volume(5.0),
            (DOWN, true) => return self.volume(-5.0),
            (X, true) => {
                let (w, h) = self.g.size();
                self.menu = Some((Menu::Subs, w / 2.0, h));
                self.menu_sel = 0;
                return;
            }
            (Y, true) => {
                let (w, h) = self.g.size();
                self.menu = Some((Menu::Audio, w / 2.0, h));
                self.menu_sel = 0;
                return;
            }
            (LEFT | LB, _) => Act::Prev,
            (RIGHT | RB, _) => Act::Next,
            (A, _) => if self.v.fit { Act::Actual } else { Act::Fit },
            (UP, _) => Act::Zoom(1),
            (DOWN, _) => Act::Zoom(-1),
            (X, _) => Act::Rot(1),
            (Y, _) => Act::Slideshow,
            _ => return,
        };
        self.act(a)
    }
}
