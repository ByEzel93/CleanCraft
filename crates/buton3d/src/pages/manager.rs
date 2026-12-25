//! İnceleme sayfası: simgelere daralmış menünün yanında duran beyaz yönetici. Solda bölmeler, ortada türler, sağda
//! satırlar durur; bölünecek bir şey yoksa sütunlar azalır.

use super::data::{order, size_text, Family, Group, Item, Shelf, Sort};
use super::flow::{Event, Flow, Stage};
use super::kit::{wash, Pen, WHITE};
use super::sheet::{arrow, back, check, choice, main_button, menu, pill, search, tile, Tones, GREY, INK, RADIUS, RULE};
use super::SLIM;
use crate::widgets::{color, info};
use crate::{Icon, Theme};
use egui::{vec2, Align2, Color32, CornerRadius, Rect, ScrollArea, Sense, Ui, UiBuilder};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Menu {
    Sort,
    Filter,
    Pick,
}

/// Dizili listenin neye göre dizildiği: grup, bölme, tür, sıra, ters mi, süzgeç, aranan, satır sayısı ve toplam boyut.
pub(super) type Shown = (usize, usize, Option<usize>, Sort, bool, Option<usize>, String, usize, u64);

/// Yöneticinin açık yeri ve ayarları.
#[derive(Default)]
pub(super) struct Manager {
    pub query: String,
    /// Arama kutusu açık.
    searching: bool,
    sort: Sort,
    turned: bool,
    /// Uygulanan süzgeç: `None` hepsi, `Some(n)` grubun `n`. süzgeci, sondan sonrası "seçilenler".
    filter: Option<usize>,
    menu: Option<Menu>,
    /// Görünen satırlar ve neye göre dizildikleri; her karede baştan dizilmez.
    pub shown: Option<(Shown, Vec<usize>)>,
    /// Açık olan grup; değişince bölme ve tür baştan seçilir.
    group: Option<usize>,
    shelf: usize,
    /// Boşsa ilk görünen tür.
    family: Option<usize>,
    /// Son karede görünen, simgesi olmayan satırların numaraları.
    pub bare: Vec<usize>,
}

impl Manager {
    pub fn forget(&mut self) {
        *self = Self { sort: self.sort, turned: self.turned, ..Self::default() };
    }
}

const HEAD: f32 = 56.0;
const FOOT: f32 = 68.0;
/// Beyaz sayfanın pencere kenarına uzaklığı; solunda menünün simgeleri durur.
const EDGE: f32 = 9.0;
/// Yalnız yazı duran sütunun ve simgeli sütunun genişliği.
const NAMES: f32 = 258.0;
const KINDS: f32 = 301.0;

/// Bir sütundaki satır.
struct Line {
    /// Seçilince geri gelen sıra.
    at: usize,
    icon: Option<(Icon, Option<Icon>, Theme)>,
    name: String,
    size: String,
    /// Seçilenlerin toplamı; boşsa rozet yoktur.
    picked: String,
    empty: bool,
}

/// Adet ve boyut toplamı: hepsi ve seçilenler.
#[derive(Clone, Copy, Default)]
struct Sum {
    count: usize,
    bytes: u64,
    picked: usize,
    picked_bytes: u64,
}

impl Sum {
    fn add(&mut self, it: &Item) {
        self.count += 1;
        self.bytes += it.bytes;
        if it.picked {
            self.picked += 1;
            self.picked_bytes += it.bytes;
        }
    }
    fn of<'a>(items: impl Iterator<Item = &'a Item>) -> Self {
        let mut sum = Self::default();
        items.for_each(|it| sum.add(it));
        sum
    }
    fn line(&self, at: usize, icon: Option<(Icon, Option<Icon>, Theme)>, name: &str, [unit, other]: [&str; 2]) -> Line {
        let size = match self.count {
            0 if unit.is_empty() => "0 KB".to_owned(),
            n if self.bytes == 0 => format!("{n} {}", if unit.is_empty() { other } else { unit }),
            _ => size_text(self.bytes),
        };
        let picked = match self.picked {
            0 => String::new(),
            n if self.picked_bytes == 0 => n.to_string(),
            _ => size_text(self.picked_bytes),
        };
        Line { at, icon, name: name.to_owned(), size, picked, empty: self.count == 0 }
    }
}

/// Bölmelerin ya da türlerin sütunu; basılanın sırasını döndürür.
fn column(p: &mut Pen, salt: &str, r: Rect, lines: &[Line], chosen: usize, tones: &Tones) -> Option<usize> {
    let (o, st, theme) = (p.o, p.st, p.theme);
    let mut hit = None;
    p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(salt), |ui| {
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            for l in lines {
                ui.spacing_mut().item_spacing.y = if l.icon.is_some() { 4.0 } else { 6.0 };
                let h = if l.icon.is_some() { 64.0 } else { 40.0 };
                let (rect, resp) = ui.allocate_exact_size(vec2(r.width(), h), Sense::click());
                info(&resp, true, &l.name);
                let p = &mut Pen::new(ui, o, st, theme);
                let (x, mid, on) = (rect.left() - o.x, rect.center().y - o.y, l.at == chosen);
                match (on, l.icon.is_some()) {
                    (true, true) => drop(p.ui.painter().rect_filled(rect, 9.0, tones.family)),
                    (true, false) => wash(p.ui, rect, 8.0, tones.shelf),
                    _ if resp.hovered() => drop(p.ui.painter().rect_filled(rect, 8.0, tones.hover)),
                    _ => {}
                }
                match l.icon {
                    Some((icon, emblem, theme)) => {
                        // Boş olan tür geride durur.
                        let full = p.ui.opacity();
                        if l.empty {
                            p.ui.set_opacity(full * 0.5);
                        }
                        let badge = if l.picked.is_empty() { 0.0 } else { pill(p, x + r.width() - 12.0, mid, &l.picked, tones) + 8.0 };
                        p.object(x + 32.0, mid, 36.0, &theme, icon, emblem);
                        let w = r.width() - 66.0 - badge - 12.0;
                        p.line(x + 66.0, mid - 9.5, w, &l.name, st.m(15.0), INK);
                        p.line(x + 66.0, mid + 10.5, w, &l.size, st.m(13.0), GREY);
                        p.ui.set_opacity(full);
                    }
                    None => p.line(x + 14.0, mid, r.width() - 28.0, &l.name, st.m(15.0), if on { INK } else { GREY }),
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    hit = Some(l.at);
                }
            }
        });
    });
    hit
}

/// Bir grubun türleri, bölmesinin sırası ve kendi sırasıyla.
fn families(shelves: &[Shelf]) -> impl Iterator<Item = (usize, usize, &Family)> {
    shelves.iter().enumerate().flat_map(|(s, shelf)| shelf.families.iter().map(move |f| (s, f))).enumerate().map(|(n, (s, f))| (s, n, f))
}

impl Flow {
    pub(super) fn review(&mut self, page: &mut Pen, open: usize, area: Rect) -> Option<Event> {
        let open = open.min(self.section.groups.len().saturating_sub(1));
        self.manager.bare.clear();
        if self.section.groups.is_empty() {
            self.stage = Stage::Results;
            return None;
        }
        if self.manager.group != Some(open) {
            (self.manager.group, self.manager.shelf, self.manager.family) = (Some(open), 0, None);
        }
        let busy = self.ask.is_some() || self.manager.menu.is_some();
        let sheet = Rect::from_min_max(area.min + vec2(SLIM + 3.0, EDGE), area.max - vec2(EDGE, EDGE));
        let p = &mut Pen::new(page.ui, sheet.min, page.st, page.theme);
        *p.ui.visuals_mut() = egui::Visuals::light();
        let (w, tones) = (p.st.words.clone(), Tones::of(&p.theme));
        let (wide, high) = (sheet.width(), sheet.height());
        let line = |p: &Pen, x: f32, y: f32, w: f32, h: f32, c: Color32| {
            p.ui.painter().rect_filled(p.rect(x, y, w, h), 0.0, c);
        };
        // Sayfanın üstüne basmak pencereyi oynatmaz; üst şerit yine tutulup sürüklenir.
        p.ui.interact(sheet.with_min_y(sheet.top() + HEAD), p.ui.id().with("sayfa"), Sense::click_and_drag());
        p.ui.painter().rect_filled(sheet, RADIUS, WHITE);
        let low_corners = CornerRadius { nw: 0, ne: 0, sw: RADIUS as u8, se: RADIUS as u8 };
        p.ui.painter().rect_filled(p.rect(0.0, high - FOOT, wide, FOOT), low_corners, tones.foot);
        line(p, 0.0, HEAD - 1.0, wide, 1.0, Color32::from_gray(238));
        line(p, 0.0, HEAD, wide, 1.0, Color32::from_gray(248));

        // Üst şerit.
        let group = &self.section.groups[open];
        let title = [&group.manager, &self.section.manager, &self.section.title].into_iter().find(|t| !t.is_empty()).map_or("", |t| t.as_str());
        p.text(wide / 2.0, HEAD / 2.0, Align2::CENTER_CENTER, title, p.st.m(15.0), INK);
        let back = back(p, 29.0, HEAD / 2.0, &tones);
        let m = &mut self.manager;
        // Boyutu olmayan satırlar ada göre dizilir.
        let sized = group.items.iter().any(|it| it.bytes > 0);
        let by = if m.sort == Sort::Size && !sized { Sort::Name } else { m.sort };
        let sort = match by {
            Sort::Size => w.by_size,
            Sort::Name => w.by_name,
            Sort::Date => w.by_date,
        };
        let sort = if m.turned { format!("{sort} ↑") } else { sort.to_owned() };
        let (hit, sw) = choice(p, "sirala", wide - 30.0, HEAD / 2.0, true, w.sort_by, &sort, &tones);
        if hit {
            m.menu = Some(Menu::Sort);
        }
        let (typing, shut) = (m.searching, p.ui.input(|i| i.key_pressed(egui::Key::Escape)));
        search(p, wide - 30.0 - sw - 18.0, HEAD / 2.0, &mut m.query, &mut m.searching, &tones);
        if typing && shut {
            // Esc önce aramayı bırakır.
            m.query.clear();
            m.searching = false;
        }

        // Sol sütun: özet kartında kartın bölmeleri, öbür sayfalarda sayfanın listeleri.
        let summary = self.section.summary;
        let theme = p.theme;
        let mut go = open;
        let section_unit = self.section.unit.clone();
        m.shelf = m.shelf.min(group.shelves.len().saturating_sub(1));
        let kinds: Vec<(usize, &Family)> = families(&group.shelves).filter(|(s, ..)| *s == m.shelf).map(|(_, n, f)| (n, f)).collect();
        let three = kinds.len() > 1;
        // Sayfanın bir listesi türlere ayrılıyorsa sol sütun bütün listelerde yalnız adlardan oluşur.
        let plain = summary || self.section.groups.iter().any(|g| g.shelves.iter().any(|s| s.families.len() > 1));
        let low = high - FOOT;
        let mut x = 0.0;
        let lefts: Vec<Line> = if summary {
            group
                .shelves
                .iter()
                .enumerate()
                .map(|(i, s)| Line { at: i, icon: None, name: s.name.clone(), size: String::new(), picked: String::new(), empty: false })
                .collect()
        } else {
            let icon = |g: &Group| (!plain).then(|| (g.icon, None, g.theme.unwrap_or(theme)));
            self.section.groups.iter().enumerate().map(|(i, g)| Sum::of(g.items.iter()).line(i, icon(g), &g.name, [&g.unit, &section_unit])).collect()
        };
        if lefts.len() > 1 {
            let (width, top) = if plain { (NAMES, HEAD + 26.0) } else { (KINDS, HEAD + 18.0) };
            let chosen = if summary { m.shelf } else { open };
            if let Some(i) = column(p, "bolmeler", p.rect(12.0, top, width - 24.0, low - top), &lefts, chosen, &tones) {
                if summary {
                    (m.shelf, m.family, m.filter) = (i, None, None);
                } else {
                    go = i;
                }
            }
            line(p, width, HEAD, 1.0, low - HEAD, RULE);
            x = width;
        }

        // Orta sütun: türler; önce en çok önerilen, sonra en büyük, boşlar sonda. İşaretledikçe yer değiştirmezler.
        let mut family = kinds.first().map(|k| k.0);
        if three {
            let shelf = &group.shelves[m.shelf];
            let mut sums = vec![Sum::default(); families(&group.shelves).count()];
            let smart = |n: usize| group.items.iter().filter(|it| it.family == n && it.smart && !it.locked).map(|it| it.bytes).sum::<u64>();
            group.items.iter().for_each(|it| {
                if let Some(s) = sums.get_mut(it.family) {
                    s.add(it);
                }
            });
            let mut lines: Vec<([u64; 2], Line)> = kinds
                .iter()
                .map(|(n, f)| {
                    (
                        [smart(*n), sums[*n].bytes],
                        sums[*n].line(*n, Some((f.icon, f.emblem, group.theme.unwrap_or(theme))), &f.name, [&group.unit, &section_unit]),
                    )
                })
                .collect();
            lines.sort_by_key(|(bytes, l)| (l.empty, std::cmp::Reverse(*bytes)));
            let lines: Vec<Line> = lines.into_iter().map(|l| l.1).collect();
            family = m.family.filter(|f| kinds.iter().any(|k| k.0 == *f)).or(lines.first().map(|l| l.at));
            p.line(x + 26.5, HEAD + 41.0, KINDS - 48.0, &shelf.name, p.st.b(17.0), INK);
            let y = HEAD + 59.0 + p.wrapped(x + 26.5, HEAD + 59.0, KINDS - 48.0, 3, 20.0, &shelf.note, p.st.r(14.5), GREY) + 17.0;
            if let Some(f) = column(p, "turler", p.rect(x + 12.5, y, KINDS - 25.0, low - y), &lines, family.unwrap_or(0), &tones) {
                (m.family, m.filter) = (Some(f), None);
                family = Some(f);
            }
            x += KINDS;
            line(p, x, HEAD, 1.0, low - HEAD, RULE);
        }

        // Sağ sütun: başlık, seçim, satırlar.
        let kind = family.and_then(|f| kinds.iter().find(|k| k.0 == f)).map(|k| k.1);
        let (name, note) = match kind {
            Some(f) if three || summary => (f.name.clone(), f.note.clone()),
            _ => (group.name.clone(), group.note.clone()),
        };
        let icon = kind.map_or((group.icon, None), |f| (f.icon, f.emblem));
        let skin = group.theme.unwrap_or(theme);
        let g = &mut self.section.groups[open];
        let family = family.filter(|_| three || summary);
        let (left, right) = (x + 26.5, wide - 26.0);
        let room = right - left;
        p.line(left, HEAD + 41.0, room, &name, p.st.b(17.0), INK);
        let mut y = HEAD + 56.0;
        if !note.is_empty() {
            y += 3.0 + p.wrapped(left, y + 3.0, room.min(640.0), 3, 20.0, &note, p.st.r(14.5), GREY);
        }
        let tools = y + 34.0;
        y = tools + 20.0;
        // Süzgeç, "seçilenler"den sonra bitmeyen gruba geçince düşer.
        m.filter = m.filter.filter(|f| *f <= g.filters.len());
        let q = m.query.trim().to_lowercase();
        let key: Shown = (open, m.shelf, family, by, m.turned, m.filter, q.clone(), g.items.len(), g.bytes());
        if m.shown.as_ref().is_none_or(|s| s.0 != key) {
            let last = g.filters.len();
            let fits = |it: &Item| match m.filter {
                None => true,
                Some(f) if f == last => it.picked,
                Some(f) => it.fits >> f & 1 == 1,
            };
            let mine = |it: &Item| family.is_none_or(|f| f == it.family);
            let found = order(&g.items, by, m.turned, |it| mine(it) && fits(it) && (q.is_empty() || it.name.to_lowercase().contains(&q)));
            m.shown = Some((key, found));
        }
        let order: &[usize] = m.shown.as_ref().map_or(&[], |s| &s.1);
        let free = || order.iter().map(|k| &g.items[*k]).filter(|it| !it.locked);
        let side = g.side.and_then(|s| g.sides.get(s)).cloned();
        let state = match () {
            () if side.is_some() => side.as_deref().unwrap_or_default(),
            () if free().all(|it| it.picked == it.smart) => w.smart,
            () if free().all(|it| it.picked) => w.all,
            () if free().all(|it| !it.picked) => w.none,
            () => w.own_choice,
        };
        if free().next().is_some() && choice(p, "sec", left - 2.0, tools, false, w.select_by, state, &tones).0 {
            m.menu = Some(Menu::Pick);
        }
        let shown_as = match m.filter {
            None => w.everything,
            Some(f) => g.filters.get(f).map_or(w.selected, |f| f[1].as_str()),
        };
        if g.items.len() > 1 && choice(p, "suz", right - 4.0, tools, true, w.show_by, shown_as, &tones).0 {
            m.menu = Some(Menu::Filter);
        }
        if order.is_empty() {
            let text = if q.is_empty() && m.filter.is_none() { &self.section.empty_title } else { w.nothing };
            p.text(left + room / 2.0, (y + low) / 2.0, Align2::CENTER_CENTER, text, p.st.r(15.0), GREY);
        }
        let mut asked = None;
        let list = p.rect(x + 8.0, y, wide - x - 12.0, low - y);
        let before = g.picked().count();
        rows(p, list, (open, m.shelf, family), g, order, &Look { icon, skin, sized, busy, tones }, &mut m.bare, &mut asked);
        if g.picked().count() != before {
            g.side = None;
        }

        // Alt şerit, açılan listelerin altında kalır: özet kartında yalnızca o kartın seçtikleri sayılır.
        let sum = self.section.groups.iter().enumerate().filter(|(i, _)| !summary || *i == open).fold(Sum::default(), |mut sum, (_, g)| {
            g.picked().for_each(|it| sum.add(it));
            sum
        });
        let g = &self.section.groups[open];
        let unit = if summary && !g.unit.is_empty() { &g.unit } else { &section_unit };
        let text = w.picked.replace("{}", &format!("{} {unit}", sum.count));
        let foot = high - FOOT / 2.0;
        if sum.bytes > 0 {
            let size = size_text(sum.bytes);
            let (a, b) = (p.width(&text, p.st.m(15.0)), p.width(&size, p.st.m(15.0)));
            let from = (wide - a - b - 18.0) / 2.0;
            p.text(from, foot, Align2::LEFT_CENTER, &text, p.st.m(15.0), INK);
            line(p, from + a + 9.0, foot - 8.0, 1.0, 16.0, Color32::from_gray(200));
            p.text(from + a + 18.0, foot, Align2::LEFT_CENTER, &size, p.st.m(15.0), GREY);
        } else {
            p.text(wide / 2.0, foot, Align2::CENTER_CENTER, &text, p.st.m(15.0), INK);
        }
        let label = if summary { w.done } else { self.section.verb.as_str() };
        let act = main_button(p, "ana", wide - 16.0, foot, label, summary || sum.count > 0, &tones);

        // Açılan listeler.
        let g = &mut self.section.groups[open];
        let closed = match m.menu {
            None => false,
            Some(Menu::Sort) => {
                let kinds = [(Sort::Size, w.by_size), (Sort::Name, w.by_name), (Sort::Date, w.by_date)];
                let dated = g.items.iter().any(|it| it.date.is_some());
                let fits = |s: Sort| (s != Sort::Size || sized) && (s != Sort::Date || dated);
                let kinds: Vec<_> = kinds.into_iter().filter(|k| fits(k.0)).collect();
                let rows: Vec<_> = kinds.iter().map(|(s, name)| ("", *name, *s == by)).collect();
                let hit = menu(p, area, "sira-listesi", wide - 24.0 - 190.0, HEAD - 10.0, 190.0, &rows, &tones);
                if let Some((s, _)) = hit.flatten().and_then(|i| kinds.get(i)) {
                    // Aynısına yeniden basmak sırayı ters çevirir.
                    m.turned = *s == by && !m.turned;
                    m.sort = *s;
                }
                hit.is_some()
            }
            Some(Menu::Pick) => {
                let mut rows = vec![("", w.smart, state == w.smart), ("", w.all, state == w.all), ("", w.none, state == w.none)];
                rows.extend(g.sides.iter().enumerate().map(|(i, s)| ("", s.as_str(), g.side == Some(i))));
                let hit = menu(p, area, "secim-listesi", left - 8.0, tools + 18.0, 190.0, &rows, &tones);
                if let Some(i) = hit.flatten().filter(|i| *i > 2) {
                    asked = Some(Event::Side(open, i - 3));
                } else if let Some(i) = hit.flatten() {
                    g.side = None;
                    // Yalnızca görünen satırlara dokunur.
                    for k in order {
                        let it = &mut g.items[*k];
                        it.picked = !it.locked && (i == 1 || (i == 0 && it.smart));
                    }
                }
                hit.is_some()
            }
            Some(Menu::Filter) => {
                let mut rows = vec![("", w.everything, m.filter.is_none()), ("", w.selected, m.filter == Some(g.filters.len()))];
                let mut title = "";
                for (i, [head, name]) in g.filters.iter().enumerate() {
                    rows.push((if head == title { "" } else { head }, name, m.filter == Some(i)));
                    title = head;
                }
                let hit = menu(p, area, "suzgec-listesi", right - 240.0, tools + 18.0, 240.0, &rows, &tones);
                if let Some(i) = hit.flatten() {
                    m.shown = None;
                    m.filter = match i {
                        0 => None,
                        1 => Some(g.filters.len()),
                        i => Some(i - 2),
                    };
                }
                hit.is_some()
            }
        };
        if closed {
            m.menu = None;
        }

        if go != open {
            self.stage = Stage::Review(go);
            self.manager.filter = None;
        }
        let esc = !busy && !typing && shut;
        if asked.is_some() {
            return asked;
        }
        if act && !summary {
            return self.clean(None);
        }
        if back || act || esc {
            self.manager.forget();
            self.back_to_map();
            self.stage = Stage::Results;
        }
        None
    }

    /// Son karede görünen satırlardan simgesi olmayanların numaraları. Uygulama simgeyi bulup [`Flow::dress`] ile verir.
    pub fn bare(&self) -> &[usize] {
        &self.manager.bare
    }

    pub fn dress(&mut self, tag: usize, image: egui::load::SizedTexture) {
        self.section.groups.iter_mut().flat_map(|g| &mut g.items).filter(|it| it.tag == tag).for_each(|it| it.image = Some(image));
    }
}

/// Satırların ortak görünümü.
struct Look {
    icon: (Icon, Option<Icon>),
    skin: Theme,
    /// Listede boyutu olan satır var.
    sized: bool,
    /// Açık listenin altındaki satırlara basılmaz.
    busy: bool,
    tones: Tones,
}

const ROW: f32 = 72.0;

#[allow(clippy::too_many_arguments)]
fn rows(
    p: &mut Pen,
    list: Rect,
    salt: (usize, usize, Option<usize>),
    g: &mut Group,
    order: &[usize],
    look: &Look,
    bare: &mut Vec<usize>,
    asked: &mut Option<Event>,
) {
    let (o, st, theme, tones) = (p.o, p.st, p.theme, &look.tones);
    let wide = list.width() - 10.0;
    p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("satirlar"), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().id_salt(("satirlar", salt)).auto_shrink(false).show_rows(ui, ROW, order.len(), |ui, range| {
            for i in &order[range] {
                // Açılmış klasörün kutusu altındakilerin hepsini işaretler ya da bırakır.
                let below = if g.items[*i].inside == Some(true) { g.below(*i) } else { 0..0 };
                let whole = !below.is_empty() && g.items[below.clone()].iter().all(|it| it.picked || it.locked);
                let mut turn = false;
                let it = &mut g.items[*i];
                let (rect, resp) = ui.allocate_exact_size(vec2(wide, ROW), Sense::click());
                let mut p = Pen::new(ui, o, st, theme);
                let (edge, mid) = (rect.left() - o.x, rect.center().y - o.y);
                let end = edge + wide;
                let x = edge + it.depth as f32 * 30.0;
                if resp.contains_pointer() {
                    p.ui.painter().rect_filled(rect.shrink2(vec2(0.0, 4.0)), 10.0, tones.hover);
                }
                let free = !it.locked || !below.is_empty();
                let hit = check(&mut p, ("satir", salt.0, *i), x + 28.0, mid, it.picked || whole, &it.name, free, tones);
                if hit || resp.clicked() {
                    turn = !below.is_empty();
                    it.picked ^= !it.locked;
                }
                if let Some(open) = it.inside {
                    if arrow(&mut p, ("ok", salt.0, *i), x + 9.0, mid, open, st.words.inside, !look.busy, tones) {
                        *asked = Some(Event::Inside(it.tag));
                    }
                }
                match (it.picture, it.image) {
                    (Some(picture), _) => p.photo(x + 76.0, mid, 44.0, picture),
                    (None, Some(image)) => p.image(x + 76.0, mid, 40.0, image),
                    (None, None) => {
                        if !it.no_file {
                            bare.push(it.tag);
                        }
                        let (icon, emblem) = it.mark.map_or(look.icon, |m| (m, None));
                        p.object(x + 76.0, mid, 34.0, &look.skin, icon, emblem);
                    }
                }
                // Sağda küçük düğme ve boyut durur: dosyası olan satırı klasöründe gösterir, olmayanınki açıklamasını okutur.
                let size = end - if look.sized { 98.0 } else { 14.0 };
                let shows = !it.tip.is_empty();
                if shows && it.no_file {
                    tile(&mut p, ("bilgi", salt.0, *i), size - 40.0, mid, Icon::Info, &it.tip, false, tones);
                } else if shows && tile(&mut p, ("goster", salt.0, *i), size - 40.0, mid, Icon::Folder, st.words.reveal, !look.busy, tones) {
                    *asked = Some(Event::Reveal(it.tag));
                }
                let room = size - if shows { 64.0 } else { 14.0 } - (x + 114.0);
                if it.detail.is_empty() {
                    p.line(x + 114.0, mid, room, &it.name, st.m(15.0), INK);
                } else {
                    p.line(x + 114.0, mid - 10.0, room, &it.name, st.m(15.0), INK);
                    p.line(x + 114.0, mid + 11.0, room, &it.detail, st.r(13.0), GREY);
                }
                if it.bytes > 0 {
                    p.text(size, mid, Align2::LEFT_CENTER, &size_text(it.bytes), st.m(14.0), GREY);
                }
                // Finder'daki gibi: üstündeyken boşluk tuşu göz atar.
                let space = || p.ui.ctx().memory(|m| m.focused().is_none()) && p.ui.input(|i| i.key_pressed(egui::Key::Space));
                if resp.hovered() && !it.no_file && !look.busy && space() {
                    *asked = Some(Event::Look(it.tag));
                }
                let ink = color(tones.ink);
                egui::Popup::context_menu(&resp).style(move |s: &mut egui::Style| pale(s, ink)).show(|ui| context(ui, st, it, asked));
                if shows && !it.no_file {
                    resp.on_hover_text(&it.tip);
                }
                if turn {
                    g.items[below].iter_mut().filter(|it| !it.locked).for_each(|it| it.picked = !whole);
                }
            }
        });
    });
}

/// Beyaz sayfanın üstünde açılan menünün görünüşü; üstüne gelinen satır `ink` renginde dolar.
fn pale(style: &mut egui::Style, ink: Color32) {
    style.visuals = egui::Visuals::light();
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = vec2(8.0, 5.0);
    for w in [&mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active] {
        (w.weak_bg_fill, w.bg_fill, w.expansion) = (ink, ink, 0.0);
        w.fg_stroke.color = WHITE;
    }
}

/// Satırın sağ tık menüsü.
fn context(ui: &mut Ui, st: &super::Style, it: &mut Item, asked: &mut Option<Event>) {
    let mut line = |ui: &mut Ui, on: bool, text: &str, event: Option<Event>| {
        if on && ui.button(text).clicked() {
            *asked = event.or(*asked);
            ui.close();
            return true;
        }
        false
    };
    let file = !it.no_file && !it.tip.is_empty();
    line(ui, file, st.words.reveal, Some(Event::Reveal(it.tag)));
    line(ui, file, st.words.open, Some(Event::Launch(it.tag)));
    line(ui, file, st.words.look, Some(Event::Look(it.tag)));
    line(ui, file, st.words.info, Some(Event::Info(it.tag)));
    if line(ui, !it.locked, if it.picked { st.words.unpick } else { st.words.pick }, None) {
        it.picked = !it.picked;
    }
    line(ui, it.ignorable, st.words.ignore, Some(Event::Ignore(it.tag)));
    for (n, (name, on)) in it.choices.iter().enumerate() {
        let text = if *on { format!("✓ {name}") } else { name.clone() };
        line(ui, !it.locked, &text, Some(Event::Choose(it.tag, n)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_counted_over_all_shelves() {
        let family = |name: &str| Family::new(Icon::Clock, name, "");
        let shelves = [Shelf::new("A", "", vec![family("a"), family("b")]), Shelf::new("B", "", vec![family("c")])];
        assert_eq!(families(&shelves).map(|(s, n, f)| (s, n, f.name.as_str())).collect::<Vec<_>>(), [(0, 0, "a"), (0, 1, "b"), (1, 2, "c")]);
    }

    #[test]
    fn a_line_tells_what_is_there_and_what_is_picked() {
        let line = |items: &[Item], unit: &str| {
            let l = Sum::of(items.iter()).line(0, None, "x", [unit, "öğe"]);
            (l.size, l.picked, l.empty)
        };
        let own = |s: &str, p: &str, e| (s.to_owned(), p.to_owned(), e);
        assert_eq!(line(&[], ""), own("0 KB", "", true));
        assert_eq!(line(&[Item::new("a", "", 2000), Item::new("b", "", 1000).unpicked()], ""), own("3 KB", "2 KB", false));
        assert_eq!(line(&[Item::new("a", "", 0), Item::new("b", "", 0).unpicked()], "görev"), own("2 görev", "1", false));
        // Birimi olmayan grupta bölümünki yazılır.
        assert_eq!(line(&[Item::new("a", "", 0)], ""), own("1 öğe", "1", false));
    }
}
