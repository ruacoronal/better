//! Erişilebilirlik: Tab ile bütün denetimlere ulaşma ve ekran okuyucular için UI Automation ağacı.
//! Ağaç, son çizimde kaydedilen düğmelerden ve metinlerden çıkar; bir ekran okuyucu sormadıkça hiçbir şey kaydedilmez.
#![allow(non_upper_case_globals)]
use crate::app::*;
use crate::dil::tr;
use crate::gfx::{r, R};
use std::cell::{Cell, RefCell};
use windows::core::{implement, Error, IUnknown, Result, BSTR, HRESULT, VARIANT};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ekran okuyucunun istediği işi pencere iletisine çevirir: wp düğüm numarası, lp iş (0 çalıştır, 1 odakla, 2 değer, 3 metin).
pub const WM_ERISIM: u32 = WM_APP + 40;

/// Açık pencerenin metin kutusu; düğmesi olmadığı için sabit numara taşır.
const FIELD: i32 = 0x3fff_ffff;
#[derive(Clone, PartialEq, Debug)]
enum What {
    Button,
    Toggle(bool),
    Choice(bool),
    /// Listedeki dosya, bölüm ya da kart.
    Item(bool),
    Slider(f32, String),
    Edit(String),
    Text,
}
#[derive(Clone, Debug)]
struct Node {
    id: i32,
    at: RECT,
    name: String,
    what: What,
    act: Option<(Act, usize)>,
}
#[derive(Default)]
struct Tree {
    v: Vec<Node>,
    focus: Option<i32>,
    said: String,
    last_focus: Option<i32>,
}
thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static TREE: RefCell<Tree> = RefCell::default();
    static VALUE: Cell<f64> = const { Cell::new(0.0) };
    static TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}
fn node(id: i32) -> Result<Node> {
    TREE.with(|t| t.borrow().v.iter().find(|n| n.id == id).cloned()).ok_or(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)))
}

// ---------------------------------------------------------------- klavye odağı
/// Bir kümede tek durak: film şeridinde, ızgarada ve sırada okla gezilir.
fn herd(a: &Act) -> Option<u8> {
    Some(match a {
        Act::Goto(_) => 1,
        Act::Pick(_) => 2,
        Act::Group(_) => 3,
        Act::Card(..) => 4,
        Act::Tool(Tool::PageSet(_)) => 5,
        Act::HomeTab(_) => 6,
        _ => return None,
    })
}
impl App {
    fn current(&self, a: &Act) -> bool {
        match a {
            Act::Goto(i) => *i == self.idx,
            Act::Pick(i) => *i == self.home.sel,
            Act::Group(i) => *i == self.home.group,
            Act::Card(a, b) => (*a, *b) == self.home.focus,
            Act::Tool(Tool::PageSet(p)) => *p == self.page,
            Act::HomeTab(i) => *i == self.home.tab,
            _ => false,
        }
    }
    /// En üstteki pencerenin ya da menünün ilk denetimi; öncekiler onun altında kalır.
    fn front(&self) -> usize {
        let (w, h) = self.g.size();
        self.hot.iter().rposition(|q| q.r.x <= 0.0 && q.r.y <= 0.0 && q.r.w >= w && q.r.h >= h).map_or(0, |i| i + 1)
    }
    /// Tab ile gezilebilen öğelerin `hot` içindeki yerleri. Açık pencere ya da menü altındakileri kapatır.
    fn stops(&self) -> Vec<usize> {
        let from = self.front();
        let cur = |a: &Act| self.current(a);
        let has: Vec<u8> = self.hot[from..].iter().filter(|q| cur(&q.act)).filter_map(|q| herd(&q.act)).collect();
        let mut seen: Vec<u8> = vec![];
        let mut v = vec![];
        for (i, q) in self.hot.iter().enumerate().skip(from) {
            if matches!(q.act, Act::Block | Act::Canvas | Act::Caption | Act::SlReset(_) | Act::Mark(_) | Act::Feature(_)) || q.full.w < 1.0 {
                continue;
            }
            if let Some(g) = herd(&q.act) {
                if q.r.h < 4.0 || q.r.w < 4.0 || seen.contains(&g) || has.contains(&g) && !cur(&q.act) {
                    continue;
                }
                seen.push(g);
            }
            v.push(i);
        }
        v
    }
    /// Odaktaki öğenin `hot` içindeki yeri.
    pub fn focused(&self) -> Option<usize> {
        let (a, n, at) = self.kf.as_ref()?;
        let same = |q: &R| (q.x - at.x).abs() < 2.0 && (q.y - at.y).abs() < 2.0 && (q.w - at.w).abs() < 2.0;
        self.hot.iter().enumerate().filter(|(_, q)| q.act == *a).map(|(i, _)| i).nth(*n)
            // Anahtarlar basılınca eylem değiştirir (aç ↔ kapat); yer aynı kalır.
            .or_else(|| self.hot.iter().rposition(|q| same(&q.full) && !matches!(q.act, Act::Block | Act::Canvas | Act::Caption)))
    }
    fn focus_on(&mut self, i: usize) {
        let act = self.hot[i].act.clone();
        let n = self.hot[..i].iter().filter(|q| q.act == act).count();
        self.kf = Some((act, n, self.hot[i].full));
        self.moved = std::time::Instant::now();
        // Kaydırılan alanda görünmeyen denetim görünür yere getirilir.
        let (q, f) = (self.hot[i].r, self.hot[i].full);
        if q.h + 0.5 < f.h {
            let h = self.g.size().1;
            let d = f.cy() - h * 0.5;
            if self.screen == Screen::View {
                self.panel_y = (self.panel_y + d).max(0.0);
            } else {
                self.home.tby = (self.home.tby + d).clamp(0.0, self.home.max_by);
            }
        }
    }
    pub fn focus_step(&mut self, back: bool) {
        let v = self.stops();
        if v.is_empty() {
            return;
        }
        let at = self.focused().and_then(|i| v.iter().position(|&j| j == i));
        let n = v.len();
        let to = match (at, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        self.focus_on(v[to]);
    }
    /// Denetimi fareyle tıklanmış gibi çalıştırır; menüler denetimin yanında açılır.
    pub fn press_at(&mut self, i: usize) {
        let (a, q) = (self.hot[i].act.clone(), self.hot[i].r);
        if matches!(a, Act::Slide(_)) {
            return;
        }
        let m = std::mem::replace(&mut self.mouse, (q.cx(), q.cy()));
        let had = self.menu.is_some();
        self.mods = (false, false);
        self.act(a);
        self.mouse = m;
        if !had && self.menu.is_some() {
            self.menu_sel = 0;
        }
    }
    /// Odak açıkken basılan tuş; `true` ise iş bitti.
    pub fn focus_key(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        if vk == 0x75 && !ctrl || vk == 0x09 && !ctrl && self.mu.focus.is_none() && (self.cmp.is_none() || self.kf.is_some()) {
            self.focus_step(shift);
            return true;
        }
        let Some(i) = self.focused().filter(|&i| i >= self.front()) else { return false };
        self.moved = std::time::Instant::now();
        match (vk, self.hot[i].act.clone()) {
            (0x0D | 0x20, a) if !ctrl && self.mu.focus.is_none() => {
                if !matches!(a, Act::Slide(_)) {
                    self.press_at(i);
                }
                true
            }
            (0x25..=0x28, Act::Slide(s)) if !ctrl => {
                let up = matches!(vk, 0x26 | 0x27);
                let d = if s == Sl::Seek { 5.0 / (self.p.num("duration") as f32).max(5.0) } else if shift { 0.10 } else { 0.02 };
                let v = self.sl_get(s).0;
                self.slide(s, v + if up { d } else { -d }, true);
                true
            }
            (0x1B, _) => {
                self.kf = None;
                false
            }
            _ => false,
        }
    }
    /// Klavye odağının halkası ve gerekiyorsa ekran okuyucu ağacı.
    pub fn paint_focus(&mut self) {
        if self.kf.is_some() {
            match self.focused() {
                Some(i) => {
                    let (act, full) = (self.hot[i].act.clone(), self.hot[i].full);
                    let n = self.hot[..i].iter().filter(|q| q.act == act).count();
                    self.kf = Some((act, n, full));
                    let a = self.hot[i].r;
                    if a.w > 2.0 && a.h > 2.0 && i >= self.front() {
                        let (w, h) = self.g.size();
                        let a = a.inset(-2.0);
                        let (x, y) = (a.x.max(2.0), a.y.max(2.0));
                        let a = r(x, y, a.right().min(w - 2.0) - x, a.bottom().min(h - 2.0) - y);
                        let (out, c) = (self.g.theme.canvas, self.g.theme.accent);
                        self.g.ring(a.inset(-1.5), 11.5, out.a(0.8), 1.5);
                        self.g.ring(a, 10.0, c, 2.5);
                    }
                }
                None => self.kf = None,
            }
        }
        if ON.with(|o| o.get()) {
            self.publish();
        }
    }

    // ------------------------------------------------------------ ağaç
    fn publish(&mut self) {
        let texts = self.g.rec.take().unwrap_or_default();
        let k = self.g.scale;
        let (_, h) = self.g.size();
        let mut o = POINT::default();
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut o);
        }
        let rc = |a: R| RECT { left: o.x + (a.x * k) as i32, top: o.y + (a.y * k) as i32, right: o.x + (a.right() * k) as i32, bottom: o.y + (a.bottom() * k) as i32 };
        let from = self.front();
        let mut used = vec![false; texts.len()];
        let mut v: Vec<Node> = vec![];
        let mut ids: std::collections::HashMap<i32, i32> = Default::default();
        let f = match &self.menu {
            Some((m, ..)) if self.menu_sel >= 0 => self.menu_items(*m).get(self.menu_sel as usize).and_then(|m| self.hot.iter().rposition(|q| q.act == m.act)),
            _ => self.focused(),
        };
        let mut focus = None;
        for (i, q) in self.hot.iter().enumerate().skip(from) {
            if matches!(q.act, Act::Block | Act::Canvas | Act::Caption | Act::SlReset(_)) || q.r.h < 4.0 || q.r.w < 4.0 {
                continue;
            }
            let slide = matches!(q.act, Act::Slide(_));
            // Kaydırıcının adı hemen üstündeki yazıdır.
            let area = if slide { r(q.r.x - 8.0, q.r.y - 22.0, q.r.w * 0.7, 24.0) } else { q.r.inset(-1.0) };
            let mut l: Vec<&str> = vec![];
            for (j, (a, s)) in texts.iter().enumerate() {
                if area.has((a.x.max(0.0) + 4.0, a.cy())) {
                    used[j] = true;
                    if !l.contains(&s.as_str()) {
                        l.push(s);
                    }
                }
            }
            let mut name = if q.tip.is_empty() { l.join(", ") } else { q.tip.clone() };
            let what = match &q.act {
                Act::Slide(s) => {
                    name = match s {
                        Sl::Seek => tr("Konum", "Position").into(),
                        Sl::Volume => tr("Ses düzeyi", "Volume").into(),
                        Sl::Angle => tr("Ufuk", "Level").into(),
                        Sl::Eq(b) => format!("{} Hz", crate::muzik::EQ_HZ[*b as usize]),
                        _ => name,
                    };
                    let (v, t) = self.sl_get(*s);
                    What::Slider(v, t)
                }
                Act::TagField(j) => {
                    name = crate::dil::late(crate::audio::FIELDS[*j]).into();
                    What::Edit(self.mu.edit.as_ref().map(|e| e.f[*j].text.clone()).unwrap_or_default())
                }
                Act::Search if self.home.search_on => {
                    name = tr("Ara", "Search").into(); // kutunun üstündeki yazı adı değil, değeridir
                    What::Edit(self.home.query.text.clone())
                }
                a if herd(a).is_some() => What::Item(self.current(a)),
                _ => match q.on {
                    Some((true, on)) => What::Toggle(on),
                    Some((false, on)) => What::Choice(on),
                    None => What::Button,
                },
            };
            if name.is_empty() {
                name = match &q.act {
                    Act::Max => tr("Ekranı kapla", "Maximize").into(),
                    Act::Stars(n) => format!("{} {n}", tr("Puan", "Rating")),
                    Act::Search => tr("Ara", "Search").into(),
                    a => format!("{a:?}").split(['(', ' ']).next().unwrap_or("").into(),
                };
            }
            // Anahtarın eylemi durumuyla değişir, adı değişmez.
            let base = (if matches!(what, What::Toggle(_)) { crate::loader::hash(&name) } else { crate::loader::hash(&q.act) } & 0x3fff_ffff) as i32;
            let n = ids.entry(base).or_insert(0);
            let id = base.wrapping_add(*n * 7919) & 0x3fff_ffff;
            *n += 1;
            if f == Some(i) {
                focus = Some(id);
            }
            let k = self.hot[..i].iter().filter(|p| p.act == q.act).count();
            v.push(Node { id, at: rc(q.r), name, what, act: Some((q.act.clone(), k)) });
        }
        if let Some(u) = &self.url {
            // Metin kutusunun kendisi; yazılan her tuşta değeri değişir.
            let at = v.first().map_or(RECT::default(), |n| RECT { top: n.at.top - (52.0 * k) as i32, bottom: n.at.top - (16.0 * k) as i32, left: n.at.right - (476.0 * k) as i32, right: n.at.right });
            let name = match self.ask_for {
                Ask::Url => tr("Adres", "Address"),
                Ask::Password => tr("Parola", "Password"),
                Ask::Name => tr("Yeni ad", "New name"),
                Ask::Mark | Ask::Water => tr("Yazı", "Text"),
                Ask::Album => tr("Albümün adı", "Album name"),
                Ask::AlbumName => tr("Yeni ad", "New name"),
                Ask::Tags => tr("Etiketler", "Tags"),
                Ask::Preset => tr("Hazır ayarın adı", "Preset name"),
                Ask::Page => tr("Sayfa numarası", "Page number"),
            };
            let t = if self.ask_for == Ask::Password { "•".repeat(u.text.chars().count()) } else { u.text.clone() };
            focus = focus.or(Some(FIELD));
            v.insert(0, Node { id: FIELD, at, name: name.into(), what: What::Edit(t), act: None });
        }
        let modal = from > 1;
        let edge = self.hot.get(from).filter(|_| modal).map(|q| q.r);
        for ((a, s), u) in texts.iter().zip(used) {
            // Pencere açıkken yalnızca pencerenin kendi yazıları okunur.
            if u || a.bottom() < 0.0 || a.y > h || edge.is_some_and(|e| !e.has((a.x.max(0.0) + 4.0, a.cy()))) {
                continue;
            }
            let base = (crate::loader::hash(&(s, (a.x as i32, a.y as i32))) & 0x3fff_ffff) as i32 | 0x4000_0000;
            if !v.iter().any(|n| n.id == base) {
                v.push(Node { id: base, at: rc(*a), name: s.clone(), what: What::Text, act: None });
            }
        }
        let say = self.spoken();
        let (raise, notify, moved) = TREE.with(|t| {
            let mut t = t.borrow_mut();
            let moved = t.v.len() != v.len() || t.v.iter().zip(&v).any(|(a, b)| a.id != b.id);
            t.v = v;
            t.focus = focus;
            let raise = (t.last_focus != focus).then_some(focus).flatten();
            t.last_focus = focus;
            let notify = (t.said != say).then(|| say.clone());
            t.said = say;
            (raise, notify, moved)
        });
        let hwnd = self.hwnd.0 as isize;
        unsafe {
            if moved {
                let e: IRawElementProviderSimple = Root { hwnd }.into();
                let mut id = [UiaAppendRuntimeId as i32, 0];
                let _ = UiaRaiseStructureChangedEvent(&e, StructureChangeType_ChildrenInvalidated, id.as_mut_ptr(), 2);
            }
            if let Some(id) = raise {
                let e: IRawElementProviderSimple = El { hwnd, id }.into();
                let _ = UiaRaiseAutomationEvent(&e, UIA_AutomationFocusChangedEventId);
            }
            if let Some(s) = notify.filter(|s| !s.is_empty()) {
                let e: IRawElementProviderSimple = Root { hwnd }.into();
                let _ = UiaRaiseNotificationEvent(&e, NotificationKind_Other, NotificationProcessing_MostRecent, &BSTR::from(s.as_str()), &BSTR::from("better"));
            }
        }
    }
    /// Ekranda değişince okunacak bilgi: bildirim, açılan dosya ya da seçili kart.
    fn spoken(&self) -> String {
        if let Some(t) = &self.toast {
            return t.text.clone();
        }
        match self.screen {
            Screen::View => match self.item() {
                Some(i) if self.doc() => format!("{}, {} / {}", i.title, self.page + 1, self.pages()),
                Some(i) => format!("{}, {} / {}", i.title, self.idx + 1, self.items.len()),
                None => String::new(),
            },
            Screen::Browse => self.items.get(self.home.sel).map(|i| i.title.clone()).unwrap_or_default(),
            Screen::Home => {
                let (a, b) = self.home.focus;
                self.home.rows.get(a).filter(|_| self.home.keyed).and_then(|r| r.cards.get(b)).map(|c| c.title.clone()).unwrap_or_default()
            }
        }
    }
    /// Ekran okuyucunun ya da sesle yazmanın verdiği metin alanın yerine geçer.
    fn write_field(&mut self, act: Option<Act>, t: &str) {
        let f = match act {
            None => self.url.as_mut(),
            Some(Act::TagField(j)) => self.mu.edit.as_mut().map(|e| &mut e.f[j]),
            Some(Act::Search) if self.home.search_on => {
                self.home.dirty = true;
                Some(&mut self.home.query)
            }
            _ => None,
        };
        if let Some(f) = f {
            f.all = true;
            f.insert(t);
        }
    }
    /// Ekran okuyucunun istediği iş; düğümün eylemi son çizimden bulunur.
    pub fn erisim(&mut self, id: i32, how: isize) {
        if how == 3 {
            let act = TREE.with(|t| t.borrow().v.iter().find(|n| n.id == id && matches!(n.what, What::Edit(_))).map(|n| n.act.clone().map(|a| a.0)));
            if let (Some(a), Some(t)) = (act, TEXT.with(|t| t.take())) {
                self.write_field(a, &t);
            }
            return;
        }
        let Some((act, n)) = TREE.with(|t| t.borrow().v.iter().find(|n| n.id == id).and_then(|n| n.act.clone())) else { return };
        let Some(i) = self.hot.iter().enumerate().filter(|(_, q)| q.act == act).map(|(i, _)| i).nth(n) else { return };
        match (how, &act) {
            (1, _) => self.focus_on(i),
            (2, Act::Slide(s)) => self.slide(*s, VALUE.with(|v| v.get()) as f32 / 100.0, true),
            (0, _) => self.press_at(i),
            _ => {}
        }
    }
}

/// Ekran okuyucu çalışıyor: oynatıcı denetimleri kendiliğinden gizlenmez.
pub fn reader() -> bool {
    static R: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        let mut on = BOOL(0);
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        on.as_bool() || cfg!(feature = "arac") && std::env::var_os("BETTER_OKUYUCU").is_some()
    })
}
/// Kare başında, dinleyen varsa metin kaydını açar.
pub fn begin(g: &mut crate::gfx::Gfx) {
    g.rec = ON.with(|o| o.get()).then(Vec::new);
}
/// WM_GETOBJECT yanıtı; ilk istekte kayıt açılır.
pub unsafe fn object(h: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId {
        return None;
    }
    ON.with(|o| o.set(true));
    let e: IRawElementProviderSimple = Root { hwnd: h.0 as isize }.into();
    Some(UiaReturnRawElementProvider(h, wp, lp, &e))
}
/// Pencere kapanırken sağlayıcı bağlantıları bırakılır.
pub unsafe fn gone(h: HWND) {
    if ON.with(|o| o.get()) {
        let _ = UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None::<&IRawElementProviderSimple>);
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    hwnd: isize,
}
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, ISelectionItemProvider, IRangeValueProvider, IValueProvider)]
struct El {
    hwnd: isize,
    id: i32,
}
fn none<T>() -> Result<T> {
    Err(Error::empty())
}
fn hw(h: isize) -> HWND {
    HWND(h as *mut _)
}
fn child(hwnd: isize, i: Option<usize>) -> Result<IRawElementProviderFragment> {
    match i.and_then(|i| TREE.with(|t| t.borrow().v.get(i).map(|n| n.id))) {
        Some(id) => Ok(El { hwnd, id }.into()),
        None => none(),
    }
}
fn count() -> usize {
    TREE.with(|t| t.borrow().v.len())
}
const OPTS: ProviderOptions = ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTS)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match p {
            UIA_NamePropertyId => "Better".into(),
            UIA_ControlTypePropertyId => UIA_WindowControlTypeId.0.into(),
            UIA_IsKeyboardFocusablePropertyId => true.into(),
            _ => return none(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hw(self.hwnd)) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match d {
            NavigateDirection_FirstChild => child(self.hwnd, Some(0)),
            NavigateDirection_LastChild => child(self.hwnd, count().checked_sub(1)),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut q = RECT::default();
        unsafe { GetWindowRect(hw(self.hwnd), &mut q)? };
        Ok(rect(&q))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd }.into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (x, y) = (x as i32, y as i32);
        let i = TREE.with(|t| t.borrow().v.iter().rposition(|n| x >= n.at.left && x < n.at.right && y >= n.at.top && y < n.at.bottom));
        if i.is_none() { Ok(Root { hwnd: self.hwnd }.into()) } else { child(self.hwnd, i) }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match TREE.with(|t| t.borrow().focus) {
            Some(id) => Ok(El { hwnd: self.hwnd, id }.into()),
            None => none(),
        }
    }
}
fn rect(q: &RECT) -> UiaRect {
    UiaRect { left: q.left as f64, top: q.top as f64, width: (q.right - q.left) as f64, height: (q.bottom - q.top) as f64 }
}
impl El {
    fn post(&self, how: isize) -> Result<()> {
        node(self.id)?;
        unsafe { PostMessageW(hw(self.hwnd), WM_ERISIM, WPARAM(self.id as usize), LPARAM(how)) }
    }
    fn step(&self, d: isize) -> Result<IRawElementProviderFragment> {
        let i = TREE.with(|t| t.borrow().v.iter().position(|n| n.id == self.id));
        child(self.hwnd, i.and_then(|i| i.checked_add_signed(d)))
    }
}
impl IRawElementProviderSimple_Impl for El_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTS)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let n = node(self.id)?;
        let ok = match (&n.what, p) {
            (What::Button, UIA_InvokePatternId) => true,
            (What::Toggle(_), UIA_TogglePatternId) => true,
            (What::Choice(_) | What::Item(_), UIA_InvokePatternId | UIA_SelectionItemPatternId) => true,
            (What::Slider(..), UIA_RangeValuePatternId) => true,
            (What::Edit(_), UIA_ValuePatternId) => true,
            _ => false,
        };
        if ok { unsafe { self.cast() } } else { none() }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let n = node(self.id)?;
        let text = n.what == What::Text;
        Ok(match p {
            UIA_NamePropertyId => n.name.as_str().into(),
            UIA_ControlTypePropertyId => match n.what {
                What::Button => UIA_ButtonControlTypeId,
                What::Toggle(_) => UIA_CheckBoxControlTypeId,
                What::Choice(_) => UIA_RadioButtonControlTypeId,
                What::Item(_) => UIA_ListItemControlTypeId,
                What::Slider(..) => UIA_SliderControlTypeId,
                What::Edit(_) => UIA_EditControlTypeId,
                What::Text => UIA_TextControlTypeId,
            }
            .0
            .into(),
            UIA_IsKeyboardFocusablePropertyId => (!text).into(),
            UIA_HasKeyboardFocusPropertyId => (TREE.with(|t| t.borrow().focus) == Some(self.id)).into(),
            UIA_IsEnabledPropertyId | UIA_IsContentElementPropertyId => true.into(),
            UIA_IsControlElementPropertyId => true.into(),
            UIA_AutomationIdPropertyId => format!("{:x}", self.id).as_str().into(),
            UIA_ItemStatusPropertyId => match n.what {
                What::Slider(_, t) => t.as_str().into(),
                _ => return none(),
            },
            _ => return none(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}
impl IRawElementProviderFragment_Impl for El_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match d {
            NavigateDirection_Parent => Ok(Root { hwnd: self.hwnd }.into()),
            NavigateDirection_NextSibling => self.step(1),
            NavigateDirection_PreviousSibling => self.step(-1),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            if a.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, v) in [UiaAppendRuntimeId as i32, self.id].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), v as *const i32 as *const _)?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(rect(&node(self.id)?.at))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.post(1)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd }.into())
    }
}
impl IInvokeProvider_Impl for El_Impl {
    fn Invoke(&self) -> Result<()> {
        self.post(0)
    }
}
impl IToggleProvider_Impl for El_Impl {
    fn Toggle(&self) -> Result<()> {
        self.post(0)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if node(self.id)?.what == What::Toggle(true) { ToggleState_On } else { ToggleState_Off })
    }
}
impl ISelectionItemProvider_Impl for El_Impl {
    fn Select(&self) -> Result<()> {
        self.post(0)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.post(0)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(matches!(node(self.id)?.what, What::Choice(true) | What::Item(true)).into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}
impl IRangeValueProvider_Impl for El_Impl {
    fn SetValue(&self, v: f64) -> Result<()> {
        VALUE.with(|q| q.set(v.clamp(0.0, 100.0)));
        self.post(2)
    }
    fn Value(&self) -> Result<f64> {
        Ok(if let What::Slider(v, _) = node(self.id)?.what { (v as f64 * 100.0).round() } else { 0.0 })
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(100.0)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(0.0)
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(10.0)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(2.0)
    }
}
impl IValueProvider_Impl for El_Impl {
    fn SetValue(&self, v: &windows::core::PCWSTR) -> Result<()> {
        if !matches!(node(self.id)?.what, What::Edit(_)) || v.is_null() {
            return Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into());
        }
        let s = String::from_utf16_lossy(unsafe { v.as_wide() });
        TEXT.with(|t| t.replace(Some(s)));
        self.post(3)
    }
    fn Value(&self) -> Result<BSTR> {
        Ok(if let What::Edit(s) = node(self.id)?.what { BSTR::from(s.as_str()) } else { BSTR::new() })
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}
