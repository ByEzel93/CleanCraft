//! İnceleme sayfası: simgelere daralmış menünün yanında duran beyaz yönetici. Solda bölmeler, ortada türler, süzgeçler
//! ya da takımlar, sağda satırlar durur; bölünecek bir şey yoksa sütunlar azalır.

use super::data::{order, size_text, Family, Group, Item, Shelf, Sort};
use super::flow::{Event, Flow, Stage};
use super::gallery::{gallery, Large};
use super::kit::{wash, Pen, Words, WHITE};
use super::rows::{rows, Look};
use super::sheet::{back, choice, main_button, menu, pill, search, Tones, GREY, INK, RADIUS, RULE};
use super::SLIM;
use crate::widgets::info;
use crate::{Icon, Theme};
use egui::load::SizedTexture;
use egui::{vec2, Align2, Color32, CornerRadius, Rect, ScrollArea, Sense, UiBuilder};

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
    /// Takımdan yakından bakılan fotoğrafın sırası, istenen büyüğün numarası ve gelmiş olan büyük.
    photo: Option<usize>,
    wanted: Option<usize>,
    large: Option<Large>,
    /// Arama kutusu açık.
    searching: bool,
    sort: Sort,
    turned: bool,
    /// Uygulanan süzgeç: `None` hepsi, `Some(n)` grubun `n`. süzgeci, sondan sonrası "seçilenler".
    filter: Option<usize>,
    menu: Option<Menu>,
    /// Görünen satırlar ve neye göre dizildikleri; her karede baştan dizilmez.
    pub shown: Option<(Shown, Vec<usize>)>,
    /// Bir kartın değil, sayfanın bütün listeleri açıldı.
    pub all: bool,
    /// Açık olan grup; değişince bölme ve tür baştan seçilir.
    group: Option<usize>,
    shelf: usize,
    /// Boşsa ilk görünen tür.
    family: Option<usize>,
    /// Orta sütunda açık olan takım ya da satır; boşsa ilki.
    open: Option<usize>,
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

/// Orta sütunda ne durduğu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Middle {
    /// Orta sütun yok.
    Nothing,
    /// Türler, simgeleri ve boyutlarıyla.
    Kinds,
    /// Süzgeçler, kaç satırın uyduğuyla.
    Filters,
    /// Birlikte görünen satırların takımları; sağda açık olanınkiler durur.
    Sets,
    /// Satırların kendisi; sağda açık olanın ayrıntısı durur.
    Rows,
}

impl Middle {
    fn of(g: &Group, kinds: usize) -> Self {
        match () {
            () if kinds > 1 => Self::Kinds,
            () if g.items.iter().any(|it| it.details.is_some()) => Self::Rows,
            // Açılmış bir klasörle içindekiler de birlikte durur, ama takım değildir.
            () if g.items.iter().any(|it| it.set > 0 && it.depth == 0 && it.inside != Some(true)) => Self::Sets,
            () if !g.filters.is_empty() => Self::Filters,
            () => Self::Nothing,
        }
    }
}

/// Sütundaki satırın görünüşü.
enum Face {
    /// Yalnız ad: sol sütun.
    Plain,
    /// Süzgeç başlığı; basılmaz.
    Head,
    /// Ad ve sağda sayısı.
    Count,
    Mark(Icon, Option<Icon>, Theme),
    Photo(SizedTexture),
    Image(SizedTexture),
}

impl Face {
    /// Satırın yüksekliği ve altındaki boşluk.
    fn height(&self) -> [f32; 2] {
        match self {
            Self::Plain => [40.0, 6.0],
            Self::Head | Self::Count => [32.0, 8.0],
            _ => [64.0, 4.0],
        }
    }
}

/// Bir sütundaki satır.
struct Line {
    /// Seçilince geri gelen sıra.
    at: usize,
    face: Face,
    name: String,
    size: String,
    /// Seçilenlerin toplamı ya da takımın kaç satır olduğu; boşsa rozet yoktur.
    badge: String,
    /// Rozet dolu renklidir.
    loud: bool,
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
    fn line(&self, at: usize, face: Face, name: &str, [unit, other]: [&str; 2]) -> Line {
        let size = match self.count {
            0 if unit.is_empty() => "0 KB".to_owned(),
            n if self.bytes == 0 => format!("{n} {}", if unit.is_empty() { other } else { unit }),
            _ => size_text(self.bytes),
        };
        let badge = match self.picked {
            0 => String::new(),
            n if self.picked_bytes == 0 => n.to_string(),
            _ => size_text(self.picked_bytes),
        };
        Line { at, face, name: name.to_owned(), size, badge, loud: true, empty: self.count == 0 }
    }
}

fn plain(at: usize, name: &str) -> Line {
    Line { at, face: Face::Plain, name: name.to_owned(), size: String::new(), badge: String::new(), loud: false, empty: false }
}

/// Bir sütunun satırlarını çizer; basılanın sırasını döndürür.
fn column(p: &mut Pen, salt: &str, r: Rect, lines: &[Line], chosen: usize, tones: &Tones) -> Option<usize> {
    let (o, st, theme) = (p.o, p.st, p.theme);
    let mut hit = None;
    p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(salt), |ui| {
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            for l in lines {
                let [height, gap] = l.face.height();
                ui.spacing_mut().item_spacing.y = gap;
                let head = matches!(l.face, Face::Head);
                let (rect, resp) = ui.allocate_exact_size(vec2(r.width(), height), if head { Sense::hover() } else { Sense::click() });
                let p = &mut Pen::new(ui, o, st, theme);
                let (x, mid) = (rect.left() - o.x, rect.center().y - o.y);
                if head {
                    p.line(x + 14.0, mid, r.width() - 28.0, &l.name, st.b(15.0), INK);
                    continue;
                }
                info(&resp, true, &l.name);
                let on = l.at == chosen;
                match (on, matches!(l.face, Face::Plain)) {
                    (true, true) => wash(p.ui, rect, 8.0, tones.shelf),
                    (true, false) => drop(p.ui.painter().rect_filled(rect, 9.0, tones.family)),
                    _ if resp.hovered() => drop(p.ui.painter().rect_filled(rect, 8.0, tones.hover)),
                    _ => {}
                }
                cell(p, l, on, [x, mid, r.width()], tones);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    hit = Some(l.at);
                }
            }
        });
    });
    hit
}

/// Sütundaki satırın içi: `x` solu, `mid` ortası, `w` eni.
fn cell(p: &mut Pen, l: &Line, on: bool, [x, mid, w]: [f32; 3], tones: &Tones) {
    let st = p.st;
    match &l.face {
        Face::Plain => p.line(x + 14.0, mid, w - 28.0, &l.name, st.m(15.0), if on { INK } else { GREY }),
        Face::Head | Face::Count => {
            let taken = p.width(&l.size, st.m(15.0));
            p.text(x + w - 14.0, mid, Align2::RIGHT_CENTER, &l.size, st.m(15.0), GREY);
            p.line(x + 14.0, mid, w - 40.0 - taken, &l.name, st.m(15.0), if on { INK } else { GREY });
        }
        face => {
            // Boş olan tür geride durur.
            let full = p.ui.opacity();
            if l.empty {
                p.ui.set_opacity(full * 0.5);
            }
            // Açık olan satırın zemini de soluktur.
            let pale = (!l.loud).then_some(if on { WHITE } else { tones.family });
            let badge = if l.badge.is_empty() { 0.0 } else { pill(p, x + w - 12.0, mid, &l.badge, pale, tones) + 8.0 };
            match face {
                Face::Photo(picture) => p.photo(x + 32.0, mid, 40.0, *picture),
                Face::Image(image) => p.image(x + 32.0, mid, 42.0, *image),
                Face::Mark(icon, emblem, theme) => p.object(x + 32.0, mid, 36.0, theme, *icon, *emblem),
                _ => {}
            }
            let room = w - 66.0 - badge - 12.0;
            p.line(x + 66.0, mid - 9.5, room, &l.name, st.m(15.0), INK);
            p.line(x + 66.0, mid + 10.5, room, &l.size, st.m(13.0), GREY);
            p.ui.set_opacity(full);
        }
    }
}

/// Bir grubun türleri, bölmesinin sırası ve kendi sırasıyla.
fn families(shelves: &[Shelf]) -> impl Iterator<Item = (usize, usize, &Family)> {
    shelves.iter().enumerate().flat_map(|(s, shelf)| shelf.families.iter().map(move |f| (s, f))).enumerate().map(|(n, (s, f))| (s, n, f))
}

/// Süzgeçlerin satırları: hepsi, seçilenler ve boş olmayanlar başlıklarıyla. Sıra 0 hepsi, 1 seçilenler, `n + 2` grubun
/// `n`. süzgecidir.
fn filter_lines(g: &Group, w: &Words) -> Vec<Line> {
    let mut sums = vec![Sum::default(); g.filters.len()];
    let (mut all, mut picked) = (Sum::default(), Sum::default());
    for it in &g.items {
        all.add(it);
        if it.picked {
            picked.add(it);
        }
        for (n, sum) in sums.iter_mut().enumerate() {
            if it.fits >> n & 1 == 1 {
                sum.add(it);
            }
        }
    }
    // Uygulamalar sayılır, dosyaların boyutu yazılır.
    let counts = g.faces || all.bytes == 0;
    let line = |at: usize, name: &str, sum: &Sum| Line {
        size: match counts {
            true => sum.count.to_string(),
            false if sum.bytes == 0 => "0 KB".to_owned(),
            false => size_text(sum.bytes),
        },
        ..Line { face: Face::Count, ..plain(at, name) }
    };
    let mut lines = vec![line(0, w.everything, &all)];
    let shown = || g.filters.iter().zip(&sums).enumerate().filter(|(_, (_, sum))| sum.count > 0);
    // Başlığı olmayan süzgeçler "hepsi"nin hemen altında durur.
    lines.extend(shown().take_while(|(_, (f, _))| f[0].is_empty()).map(|(n, (f, sum))| line(n + 2, &f[1], sum)));
    lines.push(line(1, w.selected, &picked));
    let mut title = "";
    for (n, ([head, name], sum)) in shown().filter(|(_, (f, _))| !f[0].is_empty()) {
        if head != title {
            lines.push(Line { face: Face::Head, ..plain(usize::MAX, head) });
            title = head;
        }
        lines.push(line(n + 2, name, sum));
    }
    lines
}

/// Takımın numarası; tek başına duran satır kendi takımıdır.
fn set_of(items: &[Item], i: usize) -> usize {
    match items[i].set {
        0 => usize::MAX - i,
        set => set,
    }
}

/// Dizili satırların takımları, aynı sırayla. Takımın adı ve resmi seçilebilen ilk satırınındır.
fn set_lines(g: &Group, order: &[usize], skin: Theme, bare: &mut Vec<usize>) -> Vec<Line> {
    let mut lines = Vec::new();
    for team in order.chunk_by(|a, b| set_of(&g.items, *a) == set_of(&g.items, *b)) {
        let first = team.iter().map(|i| &g.items[*i]).find(|it| !it.locked).unwrap_or(&g.items[team[0]]);
        let sum = Sum::of(team.iter().map(|i| &g.items[*i]));
        let face = match (first.picture, first.image) {
            (Some(picture), _) => Face::Photo(picture),
            (None, Some(image)) => Face::Image(image),
            (None, None) => {
                if !first.no_file {
                    bare.push(first.tag);
                }
                Face::Mark(g.icon, None, skin)
            }
        };
        let size = if sum.bytes > 0 { size_text(sum.bytes) } else { first.detail.clone() };
        lines.push(Line {
            size,
            badge: team.iter().filter(|i| g.items[**i].depth == 0).count().to_string(),
            face,
            ..plain(set_of(&g.items, team[0]), &first.name)
        });
    }
    lines
}

/// Beyaz sayfanın yerleri ve o karede geçerli olanlar.
struct Sheet {
    area: Rect,
    wide: f32,
    /// Alt şeridin üstü ve sayfanın altı.
    low: f32,
    high: f32,
    /// Açık bir soru ya da liste var; satırlara basılmaz.
    busy: bool,
    tones: Tones,
}

impl Sheet {
    fn rule(&self, p: &Pen, x: f32) {
        p.ui.painter().rect_filled(p.rect(x, HEAD, 1.0, self.low - HEAD), 0.0, RULE);
    }
    /// Sayfanın zemini, alt şeridi ve üst çizgisi.
    fn ground(&self, p: &Pen) {
        let whole = p.rect(0.0, 0.0, self.wide, self.high);
        // Sayfanın üstüne basmak pencereyi oynatmaz; üst şerit yine tutulup sürüklenir.
        p.ui.interact(whole.with_min_y(whole.top() + HEAD), p.ui.id().with("sayfa"), Sense::click_and_drag());
        p.ui.painter().rect_filled(whole, RADIUS, WHITE);
        let low_corners = CornerRadius { nw: 0, ne: 0, sw: RADIUS as u8, se: RADIUS as u8 };
        p.ui.painter().rect_filled(p.rect(0.0, self.low, self.wide, FOOT), low_corners, self.tones.foot);
        p.ui.painter().rect_filled(p.rect(0.0, HEAD - 1.0, self.wide, 1.0), 0.0, Color32::from_gray(238));
        p.ui.painter().rect_filled(p.rect(0.0, HEAD, self.wide, 1.0), 0.0, Color32::from_gray(248));
    }
}

/// Orta sütunun başlığı ve açıklaması; altında kalan yeri döndürür.
fn heading(p: &Pen, x: f32, w: f32, name: &str, note: &str) -> f32 {
    p.line(x + 23.0, HEAD + 41.0, w - 46.0, name, p.st.b(17.0), INK);
    let y = HEAD + 59.0;
    if note.is_empty() {
        return y;
    }
    y + p.wrapped(x + 23.0, y, w - 46.0, 5, 20.0, note, p.st.r(14.5), GREY) + 14.0
}

/// Hiç satırı olmayan liste: ortada simgesi, adı ve "her şey yolunda".
fn nothing(p: &Pen, sheet: &Sheet, x: f32, g: &Group, theme: Theme) {
    let (cx, y) = ((x + sheet.wide) / 2.0, sheet.low / 2.0 + 10.0);
    p.ui.painter().circle_filled(p.o + vec2(cx, y - 62.0), 62.0, sheet.tones.hover);
    p.object(cx, y - 62.0, 72.0, &g.theme.unwrap_or(theme), g.icon, None);
    p.centered(cx, y + 34.0, sheet.wide - x - 80.0, &g.name, p.st.b(22.0), INK);
    p.centered(cx, y + 66.0, sheet.wide - x - 80.0, p.st.words.in_order[0], p.st.r(15.0), GREY);
    p.centered(cx, y + 87.0, sheet.wide - x - 80.0, p.st.words.in_order[1], p.st.r(15.0), GREY);
}

/// Açık satırın ayrıntısı: adı, bilgileri ve uzun yazısı.
fn details(p: &mut Pen, sheet: &Sheet, x: f32, it: &Item) {
    let (left, room) = (x + 24.0, sheet.wide - x - 48.0);
    p.line(left, HEAD + 43.0, room, &it.name, p.st.b(23.0), INK);
    let Some(d) = &it.details else { return };
    let mut y = HEAD + 83.0;
    for [name, value] in &d.facts {
        let name = format!("{name}:");
        let w = p.width(&name, p.st.r(14.5));
        p.text(left, y, Align2::LEFT_CENTER, &name, p.st.r(14.5), GREY);
        p.line(left + w + 5.0, y, room - w - 5.0, value, p.st.m(14.5), INK);
        y += 23.5;
    }
    if d.text.is_empty() {
        return;
    }
    p.line(left, y + 18.0, room, &d.heading, p.st.b(16.0), INK);
    let r = p.rect(left, y + 34.0, room, sheet.low - y - 40.0);
    let (font, tag) = (p.st.r(13.5), it.tag);
    p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt("ayrinti"), |ui| {
        ScrollArea::vertical().id_salt(("ayrinti", tag)).auto_shrink(false).show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(&d.text).font(font).color(GREY)).wrap());
        });
    });
}

/// Satırların neye göre dizildiği; boyutu olmayanlar ada göre dizilir.
fn sorted(sort: Sort, g: &Group) -> Sort {
    let sized = g.items.iter().any(|it| it.bytes > 0);
    if sort == Sort::Size && !sized {
        Sort::Name
    } else {
        sort
    }
}

impl Flow {
    /// Alttaki düğme yalnızca açık listeyi mi ilgilendirir? Özet kartında düğme bir şey başlatmaz. Listelerin işi aynıysa
    /// (temizlemek) hepsinin seçtikleri birlikte gider.
    fn alone(&self) -> bool {
        let groups = &self.section.groups;
        let mut verbs = groups.iter().map(|g| &g.verb);
        let first = verbs.next();
        !self.section.summary && groups.len() > 1 && (!self.manager.all || verbs.any(|v| Some(v) != first))
    }

    pub(super) fn review(&mut self, page: &mut Pen, open: usize, area: Rect) -> Option<Event> {
        let open = open.min(self.section.groups.len().saturating_sub(1));
        self.manager.bare.clear();
        self.manager.wanted = None;
        if self.section.groups.is_empty() {
            self.stage = Stage::Results;
            return None;
        }
        if self.manager.group != Some(open) {
            let m = &mut self.manager;
            (m.group, m.shelf, m.family, m.open, m.filter) = (Some(open), 0, None, None, None);
            m.large = None;
        }
        let r = Rect::from_min_max(area.min + vec2(SLIM + 3.0, EDGE), area.max - vec2(EDGE, EDGE));
        // Yöneticinin rengi her sayfada aynıdır; simgeler bölümün renginde kalır.
        let tones = Tones::of(&Theme::VIOLET);
        let busy = self.ask.is_some() || self.manager.menu.is_some();
        let sheet = Sheet { area, wide: r.width(), low: r.height() - FOOT, high: r.height(), busy, tones };
        let p = &mut Pen::new(page.ui, r.min, page.st, page.theme);
        *p.ui.visuals_mut() = egui::Visuals::light();
        sheet.ground(p);

        let typing = self.manager.searching;
        let shut = p.ui.input(|i| i.key_pressed(egui::Key::Escape));
        let back = self.head(p, &sheet, open);
        if typing && shut {
            // Esc önce aramayı bırakır.
            self.manager.query.clear();
            self.manager.searching = false;
        }
        let (x, go) = self.areas(p, &sheet, open);
        let mut asked = None;
        if self.section.groups[open].items.is_empty() {
            nothing(p, &sheet, x, &self.section.groups[open], p.theme);
        } else {
            self.lists(p, &sheet, open, x, &mut asked);
        }
        let act = self.foot(p, &sheet, open);

        if go != open {
            self.stage = Stage::Review(go);
        }
        if asked.is_some() {
            return asked;
        }
        if act && !self.section.summary {
            return self.clean(self.alone().then_some(open));
        }
        if back || act || (!busy && !typing && shut) {
            self.manager.forget();
            self.back_to_map();
            self.stage = Stage::Results;
        }
        None
    }

    /// Üst şerit: geri, başlık, arama ve sıra. "Geri"ye basıldı mı?
    fn head(&mut self, p: &mut Pen, sheet: &Sheet, open: usize) -> bool {
        let w = p.st.words.clone();
        let group = &self.section.groups[open];
        let title = [&group.manager, &self.section.manager, &self.section.title].into_iter().find(|t| !t.is_empty()).map_or("", |t| t.as_str());
        p.text(sheet.wide / 2.0, HEAD / 2.0, Align2::CENTER_CENTER, title, p.st.m(15.0), INK);
        let back = back(p, 29.0, HEAD / 2.0, &sheet.tones);
        let m = &mut self.manager;
        if group.items.is_empty() {
            return back;
        }
        let sort = match sorted(m.sort, group) {
            Sort::Size => w.by_size,
            Sort::Name => w.by_name,
            Sort::Date => w.by_date,
        };
        let sort = if m.turned { format!("{sort} ↑") } else { sort.to_owned() };
        let (hit, sw) = choice(p, "sirala", sheet.wide - 30.0, HEAD / 2.0, true, w.sort_by, &sort, &sheet.tones);
        if hit {
            m.menu = Some(Menu::Sort);
        }
        search(p, sheet.wide - 30.0 - sw - 18.0, HEAD / 2.0, &mut m.query, &mut m.searching, &sheet.tones);
        back
    }

    /// Sol sütun: özet kartında kartın bölmeleri, öbür sayfalarda sayfanın listeleri. Tek karttan gelindiyse yoktur.
    /// Kaldığı yeri ve geçilen listeyi döndürür.
    fn areas(&mut self, p: &mut Pen, sheet: &Sheet, open: usize) -> (f32, usize) {
        let summary = self.section.summary;
        let m = &mut self.manager;
        let shelves = &self.section.groups[open].shelves;
        m.shelf = m.shelf.min(shelves.len().saturating_sub(1));
        let lines: Vec<Line> = match summary {
            true => shelves.iter().enumerate().map(|(i, s)| plain(i, &s.name)).collect(),
            false if m.all => self.section.groups.iter().enumerate().map(|(i, g)| plain(i, &g.name)).collect(),
            false => Vec::new(),
        };
        if lines.len() < 2 {
            return (0.0, open);
        }
        let mut go = open;
        let place = p.rect(12.0, HEAD + 26.0, NAMES - 24.0, sheet.low - HEAD - 26.0);
        if let Some(i) = column(p, "bolmeler", place, &lines, if summary { m.shelf } else { open }, &sheet.tones) {
            if summary {
                (m.shelf, m.family, m.open, m.filter) = (i, None, None, None);
            } else {
                go = i;
            }
        }
        sheet.rule(p, NAMES);
        (NAMES, go)
    }

    /// Orta sütun ve satırlar; `x` kaldıkları yerin soludur.
    fn lists(&mut self, p: &mut Pen, sheet: &Sheet, open: usize, mut x: f32, asked: &mut Option<Event>) {
        let (w, theme, tones) = (p.st.words.clone(), p.theme, &sheet.tones);
        let (summary, section_unit) = (self.section.summary, self.section.unit.clone());
        let m = &mut self.manager;
        let g = &mut self.section.groups[open];
        let skin = g.theme.unwrap_or(theme);
        let shelf = g.shelves.get(m.shelf).cloned();
        let kinds: Vec<(usize, Family)> = families(&g.shelves).filter(|(s, ..)| *s == m.shelf).map(|(_, n, f)| (n, f.clone())).collect();
        let middle = Middle::of(g, kinds.len());

        // Türler: önce en çok önerilen, sonra en büyük, boşlar sonda. İşaretledikçe yer değiştirmezler.
        let mut family = kinds.first().map(|k| k.0);
        if middle == Middle::Kinds {
            let lines = kind_lines(g, &kinds, skin, &section_unit);
            family = m.family.filter(|f| kinds.iter().any(|k| k.0 == *f)).or(lines.first().map(|l| l.at));
            let (name, note) = shelf.as_ref().map_or((&g.name, &g.note), |s| (&s.name, &s.note));
            let y = heading(p, x, KINDS, name, note);
            if let Some(f) = column(p, "turler", p.rect(x + 12.5, y, KINDS - 25.0, sheet.low - y), &lines, family.unwrap_or(0), tones) {
                (m.family, m.filter) = (Some(f), None);
                family = Some(f);
            }
            x += KINDS;
            sheet.rule(p, x);
        }
        let kind = family.and_then(|f| kinds.iter().find(|k| k.0 == f)).map(|k| k.1.clone());
        let named = kind.as_ref().filter(|_| middle == Middle::Kinds || summary);
        let (name, note) = named.map_or((g.name.clone(), g.note.clone()), |f| (f.name.clone(), f.note.clone()));
        let icon = kind.as_ref().map_or((g.icon, None), |f| (f.icon, f.emblem));
        let family = family.filter(|_| middle == Middle::Kinds || summary);

        let mut top = 0.0;
        if middle == Middle::Filters {
            let y = heading(p, x, NAMES + 1.0, &name, &note);
            let lines = filter_lines(g, &w);
            let chosen = m.filter.map_or(0, |f| if f == g.filters.len() { 1 } else { f + 2 });
            if let Some(i) = column(p, "suzgecler", p.rect(x + 11.0, y, NAMES - 23.0, sheet.low - y), &lines, chosen, tones) {
                m.filter = filter_at(i, g.filters.len());
            }
            x += NAMES + 1.0;
            sheet.rule(p, x);
        } else if matches!(middle, Middle::Sets | Middle::Rows) {
            top = heading(p, x, KINDS, &name, &note);
        }

        // Süzgeç, "seçilenler"den sonra bitmeyen gruba geçince düşer.
        m.filter = m.filter.filter(|f| *f <= g.filters.len());
        let q = m.query.trim().to_lowercase();
        let by = sorted(m.sort, g);
        let key: Shown = (open, m.shelf, family, by, m.turned, m.filter, q.clone(), g.items.len(), g.bytes());
        if m.shown.as_ref().is_none_or(|s| s.0 != key) {
            let found = found(g, m, family, by, &q);
            m.shown = Some((key, found));
        }
        let all: Vec<usize> = m.shown.as_ref().map_or_else(Vec::new, |s| s.1.clone());
        let mut order = all.clone();

        // "Göster": süzgeçleri kendi sütununda durmayan listelerde.
        let shown_as = match m.filter {
            None => w.everything,
            Some(f) => g.filters.get(f).map_or(w.selected, |f| f[1].as_str()),
        };
        let mut look = Look { icon, skin, busy: sheet.busy, chosen: None, tones: *tones };
        let mut places = Places { pick: None, show: None };
        match middle {
            Middle::Sets => {
                if choice(p, "suz", x + 22.0, top + 9.0, false, w.show_by, shown_as, tones).0 {
                    m.menu = Some(Menu::Filter);
                }
                places.show = Some([x + 14.0, top + 26.0]);
                let y = top + 36.0;
                let lines = set_lines(g, &all, skin, &mut m.bare);
                let chosen = m.open.filter(|o| lines.iter().any(|l| l.at == *o)).or(lines.first().map(|l| l.at)).unwrap_or(0);
                m.open = Some(column(p, "takimlar", p.rect(x + 12.5, y, KINDS - 25.0, sheet.low - y), &lines, chosen, tones).unwrap_or(chosen));
                order.retain(|i| Some(set_of(&g.items, *i)) == m.open);
                x += KINDS;
                sheet.rule(p, x);
            }
            Middle::Rows => look.chosen = m.open.filter(|o| all.contains(o)).or(all.first().copied()).or(Some(usize::MAX)),
            _ => {}
        }

        // Sağ sütun: başlık, seçim, satırlar. Ayrıntılı listede satırlar ortada, ayrıntı sağdadır.
        let narrow = middle == Middle::Rows;
        let (left, right) = (x + 26.5, if narrow { x + KINDS - 14.0 } else { sheet.wide - 26.0 });
        let mut y = match middle {
            Middle::Filters | Middle::Sets => HEAD + 24.0,
            Middle::Rows => top - 8.0,
            Middle::Kinds | Middle::Nothing => {
                p.line(left, HEAD + 41.0, right - left, &name, p.st.b(17.0), INK);
                let room = (right - left).min(if x > NAMES { 640.0 } else { 552.0 });
                HEAD + 56.0 + if note.is_empty() { 0.0 } else { 3.0 + p.wrapped(left, HEAD + 59.0, room, 4, 20.0, &note, p.st.r(14.5), GREY) }
            }
        };
        let free = || all.iter().map(|k| &g.items[*k]).filter(|it| !it.locked);
        let side = g.side.and_then(|s| g.sides.get(s)).cloned();
        let state = match () {
            () if side.is_some() => side.as_deref().unwrap_or_default(),
            // Önerilen yoksa "akıllıca" hiçbiri demektir.
            () if free().all(|it| !it.picked) && !free().any(|it| it.smart) => w.none,
            () if free().all(|it| it.picked == it.smart) => w.smart,
            () if free().all(|it| it.picked) => w.all,
            () if free().all(|it| !it.picked) => w.none,
            () => w.own_choice,
        };
        // Süzgeçli bir listede önerilen de yoksa tek tek seçilir.
        let picks = free().next().is_some() && (middle != Middle::Filters || !g.sides.is_empty() || g.items.iter().any(|it| it.smart));
        if picks {
            y += 26.0;
            if choice(p, "sec", left - 2.0, y, false, w.select_by, state, tones).0 {
                m.menu = Some(Menu::Pick);
            }
            places.pick = Some([left - 8.0, y + 18.0]);
            y += 26.0;
        } else {
            y += 6.0;
        }
        if order.is_empty() {
            let text = if q.is_empty() && m.filter.is_none() { &self.section.empty_title } else { w.nothing };
            p.text((left + right) / 2.0, (y + sheet.low) / 2.0, Align2::CENTER_CENTER, text, p.st.r(15.0), GREY);
        }
        let before = g.picked().count();
        let list = p.rect(x + 8.0, y, if narrow { KINDS - 10.0 } else { sheet.wide - x - 12.0 }, sheet.low - y);
        let hit = if middle == Middle::Sets && g.gallery {
            gallery(p, list, g, &order, &mut m.photo, m.large.as_ref(), &look, asked);
            let tag = m.photo.and_then(|i| g.items.get(i)).map(|it| it.tag);
            m.wanted = tag.filter(|t| m.large.as_ref().is_none_or(|l| l.tag != *t));
            None
        } else {
            rows(p, list, (open, m.shelf, family, m.open.filter(|_| !narrow)), g, &order, &look, &mut m.bare, asked)
        };
        if g.picked().count() != before {
            g.side = None;
        }
        if narrow {
            m.open = hit.or(look.chosen);
            x += KINDS;
            sheet.rule(p, x);
            if let Some(it) = m.open.and_then(|i| g.items.get(i)) {
                details(p, sheet, x, it);
            }
        }
        self.menus(p, sheet, open, places, &all, asked);
    }

    /// Alt şerit: seçilenler ve düğme. Özet kartında yalnızca o kartın seçtikleri sayılır.
    fn foot(&self, p: &mut Pen, sheet: &Sheet, open: usize) -> bool {
        let (w, summary) = (p.st.words.clone(), self.section.summary);
        let g = &self.section.groups[open];
        let alone = summary || self.alone();
        let mut sum = Sum::default();
        for (_, g) in self.section.groups.iter().enumerate().filter(|(i, _)| !alone || *i == open) {
            g.picked().for_each(|it| sum.add(it));
        }
        let y = sheet.high - FOOT / 2.0;
        let unit = if alone && !g.unit.is_empty() { &g.unit } else { &self.section.unit };
        let text = if sum.count == 0 { w.none_picked.to_owned() } else { w.picked.replace("{}", &format!("{} {unit}", sum.count)) };
        let sized = g.items.iter().any(|it| it.bytes > 0);
        if g.items.is_empty() && sum.count == 0 {
            // Burada seçilecek bir şey yoktur.
        } else if sum.bytes > 0 || (sum.count == 0 && sized) {
            let size = if sum.bytes > 0 { size_text(sum.bytes) } else { "0 KB".to_owned() };
            let (a, b) = (p.width(&text, p.st.m(15.0)), p.width(&size, p.st.m(15.0)));
            let from = (sheet.wide - a - b - 18.0) / 2.0;
            p.text(from, y, Align2::LEFT_CENTER, &text, p.st.m(15.0), INK);
            p.ui.painter().rect_filled(p.rect(from + a + 9.0, y - 8.0, 1.0, 16.0), 0.0, Color32::from_gray(200));
            p.text(from + a + 18.0, y, Align2::LEFT_CENTER, &size, p.st.m(15.0), GREY);
        } else {
            p.text(sheet.wide / 2.0, y, Align2::CENTER_CENTER, &text, p.st.m(15.0), INK);
        }
        if g.items.is_empty() && alone {
            return false;
        }
        let label = match () {
            () if summary => w.done,
            () if !g.verb.is_empty() => &g.verb,
            () => self.section.verb.as_str(),
        };
        // Bütün satırları kilitli olan listenin düğmesi seçim beklemeden açar.
        let on = summary || sum.count > 0 || (alone && g.ready());
        main_button(p, "ana", sheet.wide - 16.0, y, label, on, &sheet.tones)
    }

    /// Açılan listeler.
    fn menus(&mut self, p: &mut Pen, sheet: &Sheet, open: usize, places: Places, all: &[usize], asked: &mut Option<Event>) {
        let (w, tones) = (p.st.words.clone(), &sheet.tones);
        let m = &mut self.manager;
        let g = &mut self.section.groups[open];
        let by = sorted(m.sort, g);
        let closed = match (m.menu, places) {
            (None, _) => false,
            (Some(Menu::Sort), _) => {
                let kinds = [(Sort::Size, w.by_size), (Sort::Name, w.by_name), (Sort::Date, w.by_date)];
                let (sized, dated) = (g.items.iter().any(|it| it.bytes > 0), g.items.iter().any(|it| it.date.is_some()));
                let fits = |s: Sort| (s != Sort::Size || sized) && (s != Sort::Date || dated);
                let kinds: Vec<_> = kinds.into_iter().filter(|k| fits(k.0)).collect();
                let rows: Vec<_> = kinds.iter().map(|(s, name)| ("", *name, *s == by)).collect();
                let hit = menu(p, sheet.area, "sira-listesi", sheet.wide - 24.0 - 190.0, HEAD - 10.0, 190.0, &rows, tones);
                if let Some((s, _)) = hit.flatten().and_then(|i| kinds.get(i)) {
                    // Aynısına yeniden basmak sırayı ters çevirir.
                    m.turned = *s == by && !m.turned;
                    m.sort = *s;
                }
                hit.is_some()
            }
            (Some(Menu::Pick), Places { pick: Some([x, y]), .. }) => {
                let free = || all.iter().map(|k| &g.items[*k]).filter(|it| !it.locked);
                let any = free().any(|it| it.smart);
                let state = |i: usize| free().all(|it| it.picked == (i == 1 || (i == 0 && it.smart))) && g.side.is_none();
                let choices: Vec<(usize, &str)> = [(0, w.smart), (1, w.all), (2, w.none)].into_iter().filter(|c| any || c.0 > 0).collect();
                let mut rows: Vec<(&str, &str, bool)> = choices.iter().map(|(i, name)| ("", *name, state(*i))).collect();
                rows.extend(g.sides.iter().enumerate().map(|(i, s)| ("", s.as_str(), g.side == Some(i))));
                let hit = menu(p, sheet.area, "secim-listesi", x, y, 190.0, &rows, tones);
                match hit.flatten().map(|i| (i, choices.get(i).map(|c| c.0))) {
                    Some((i, None)) => *asked = Some(Event::Side(open, i - choices.len())),
                    Some((_, Some(i))) => {
                        g.side = None;
                        // Yalnızca görünen satırlara dokunur.
                        for k in all {
                            let it = &mut g.items[*k];
                            it.picked = !it.locked && (i == 1 || (i == 0 && it.smart));
                        }
                    }
                    None => {}
                }
                hit.is_some()
            }
            (Some(Menu::Filter), Places { show: Some([x, y]), .. }) => {
                let mut rows = vec![("", w.everything, m.filter.is_none()), ("", w.selected, m.filter == Some(g.filters.len()))];
                let mut title = "";
                for (i, [head, name]) in g.filters.iter().enumerate() {
                    rows.push((if head == title { "" } else { head }, name, m.filter == Some(i)));
                    title = head;
                }
                let hit = menu(p, sheet.area, "suzgec-listesi", x, y, 240.0, &rows, tones);
                if let Some(i) = hit.flatten() {
                    m.filter = filter_at(i, g.filters.len());
                }
                hit.is_some()
            }
            _ => true,
        };
        if closed {
            m.menu = None;
        }
    }

    /// Son karede görünen satırlardan simgesi olmayanların numaraları. Uygulama simgeyi bulup [`Flow::dress`] ile verir.
    pub fn bare(&self) -> &[usize] {
        &self.manager.bare
    }

    /// Haritada simgesi yerine küçük gelenler: numara ve gereken en, nokta olarak. Onlar da [`Flow::dress`] ile verilir.
    pub fn dull(&self) -> &[(usize, usize)] {
        if self.section.map.is_some() && self.stage == Stage::Results {
            &self.map.dull
        } else {
            &[]
        }
    }

    /// Yakından bakılan fotoğrafın numarası, büyüğü daha verilmediyse. Uygulama onu [`Flow::show_large`] ile verir.
    pub fn large_wanted(&self) -> Option<usize> {
        self.manager.wanted.filter(|_| matches!(self.stage, Stage::Review(_)))
    }

    pub fn show_large(&mut self, large: Large) {
        self.manager.large = Some(large);
    }

    pub fn dress(&mut self, tag: usize, image: SizedTexture) {
        if self.section.map.is_some() {
            self.map.dress(tag, image);
        }
        self.section.groups.iter_mut().flat_map(|g| &mut g.items).filter(|it| it.tag == tag).for_each(|it| it.image = Some(image));
    }
}

/// Açılan listelerin sol üst köşesi.
#[derive(Clone, Copy)]
struct Places {
    pick: Option<[f32; 2]>,
    show: Option<[f32; 2]>,
}

/// Süzgeçler sütununda ya da listesinde basılan satırın süzgeci.
fn filter_at(line: usize, count: usize) -> Option<usize> {
    match line {
        0 => None,
        1 => Some(count),
        n => Some(n - 2),
    }
}

/// Türlerin satırları.
fn kind_lines(g: &Group, kinds: &[(usize, Family)], skin: Theme, section_unit: &str) -> Vec<Line> {
    let mut sums = vec![Sum::default(); families(&g.shelves).count()];
    let mut smart = vec![0u64; sums.len()];
    for it in &g.items {
        if let (Some(sum), Some(smart)) = (sums.get_mut(it.family), smart.get_mut(it.family)) {
            sum.add(it);
            *smart += if it.smart && !it.locked { it.bytes } else { 0 };
        }
    }
    let line = |(n, f): &(usize, Family)| sums[*n].line(*n, Face::Mark(f.icon, f.emblem, skin), &f.name, [&g.unit, section_unit]);
    let mut lines: Vec<Line> = kinds.iter().map(line).collect();
    lines.sort_by_key(|l| (l.empty, std::cmp::Reverse([smart[l.at], sums[l.at].bytes])));
    lines
}

/// Türe, süzgece ve aranana uyan satırlar, sırasıyla.
fn found(g: &Group, m: &Manager, family: Option<usize>, by: Sort, query: &str) -> Vec<usize> {
    let last = g.filters.len();
    let fits = |it: &Item| match m.filter {
        None => true,
        Some(f) if f == last => it.picked,
        Some(f) => it.fits >> f & 1 == 1,
    };
    order(&g.items, by, m.turned, |it| family.is_none_or(|f| f == it.family) && fits(it) && (query.is_empty() || it.name.to_lowercase().contains(query)))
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
            let l = Sum::of(items.iter()).line(0, Face::Plain, "x", [unit, "öğe"]);
            (l.size, l.badge, l.empty)
        };
        let own = |s: &str, p: &str, e| (s.to_owned(), p.to_owned(), e);
        assert_eq!(line(&[], ""), own("0 KB", "", true));
        assert_eq!(line(&[Item::new("a", "", 2000), Item::new("b", "", 1000).unpicked()], ""), own("3 KB", "2 KB", false));
        assert_eq!(line(&[Item::new("a", "", 0), Item::new("b", "", 0).unpicked()], "görev"), own("2 görev", "1", false));
        // Birimi olmayan grupta bölümünki yazılır.
        assert_eq!(line(&[Item::new("a", "", 0)], ""), own("1 öğe", "1", false));
    }

    #[test]
    fn the_middle_column_follows_what_there_is() {
        let group = |items: Vec<Item>| Group::new(Icon::Folder, "", "", "", items);
        let mut g = group(vec![Item::new("a", "", 5)]);
        assert_eq!([Middle::of(&g, 1), Middle::of(&g, 2)], [Middle::Nothing, Middle::Kinds]);
        g.filters = vec![["Tür".into(), "Ses".into()]];
        assert_eq!(Middle::of(&g, 1), Middle::Filters);
        g.items[0].set = 1;
        assert_eq!(Middle::of(&g, 0), Middle::Sets);
        g.items[0].details = Some(Box::default());
        assert_eq!(Middle::of(&g, 0), Middle::Rows);
    }

    /// Boş süzgeç ve onun başlığı görünmez; sıra süzgecin kendisini bulur.
    #[test]
    fn filters_say_how_much_fits() {
        let mut items = vec![Item::new("a", "", 2000), Item::new("b", "", 1000).unpicked()];
        (items[0].fits, items[1].fits) = (0b0100, 0b0101);
        let mut g = Group::new(Icon::Folder, "", "", "", items);
        g.filters = [["Tür", "Ses"], ["Tür", "Resim"], ["Boyut", "Küçük"], ["Yaş", "Eski"]].map(|f| f.map(str::to_owned)).into();
        let lines = filter_lines(&g, &Words::default());
        let seen: Vec<_> = lines.iter().map(|l| (l.name.as_str(), l.size.as_str(), filter_at(l.at.min(9), 4))).collect();
        let w = Words::default();
        assert_eq!(seen[..2], [(w.everything, "3 KB", None), (w.selected, "2 KB", Some(4))]);
        assert_eq!(seen[2..].iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(), [("Tür", ""), ("Ses", "1 KB"), ("Boyut", ""), ("Küçük", "3 KB")]);
        assert_eq!((seen[3].2, seen[5].2), (Some(0), Some(2)));
    }

    #[test]
    fn sets_stand_together_and_the_one_that_stays_names_none() {
        let row = |name: &str, bytes, set| Item { set, ..Item::new(name, "", bytes) };
        let items = vec![row("kalan", 0, 1).locked(), row("a", 10, 1), row("b", 10, 1), row("tek", 30, 0)];
        let g = Group::new(Icon::Copy, "", "", "", items);
        let lines = set_lines(&g, &order(&g.items, Sort::Size, false, |_| true), Theme::TEAL, &mut Vec::new());
        assert_eq!(lines.iter().map(|l| (l.name.as_str(), l.size.as_str(), l.badge.as_str())).collect::<Vec<_>>(), [("tek", "30 B", "1"), ("a", "20 B", "3")]);
    }
}
