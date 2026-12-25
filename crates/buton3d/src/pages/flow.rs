//! Bir bölümün baştan sona akışı.

use super::data::{amount, order, size_text, Control, Group, Item, Section, Sort};
use super::kit::{dialog, faint, mixed, panel, Kind, Pen, Style, Words, WHITE};
use super::map::{Act, MapView};
use super::slot::Slot;
use super::{PAGE, SIDEBAR};
use crate::widgets::info;
use crate::{Icon, Theme};
use egui::{pos2, vec2, Align2, Color32, Rect, ScrollArea, Sense, Ui, UiBuilder};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Intro,
    Scanning,
    Results,
    /// İçindeki sayı, açık olan listenin sırası.
    Review(usize),
    Cleaning,
    Done,
    Empty,
}

/// Kullanıcının başlattığı iş; gerçek işi sen yaparsın.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ScanStarted,
    ScanStopped,
    CleanStarted,
    CleanStopped,
    /// Giriş sayfasındaki seçim ya da ayar değişti.
    ControlChanged,
    /// "Hesap ekle" düğmesi.
    AddAccount,
    /// Girişe dönüldü.
    Restarted,
    /// Satır klasöründe gösterilsin; sayı, satırın [`Item::tag`] değeri.
    Reveal(usize),
    /// Satır kendi uygulamasında açılsın.
    Launch(usize),
    /// Satıra göz atılsın.
    Look(usize),
    /// Satır bundan sonra görünmesin.
    Ignore(usize),
    /// Açılacak satırlar seçildi; [`Flow::take_openings`] numaralarını verir. Temizlik başlarken de bakılmalı.
    Open,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    StopScan,
    StopClean,
    Reset,
    Clean,
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Sort,
    Filter,
}

/// Dizili listenin neye göre dizildiği: grup, sıra, ters mi, süzgeç, aranan, satır sayısı ve toplam boyut.
type Shown = (usize, Sort, bool, Option<usize>, String, usize, u64);

/// Bölüm sayfalarını yöneten durum.
pub struct Flow {
    pub section: Section,
    pub stage: Stage,
    /// Tarama ya da temizlik ilerlemesi, 0..1.
    pub progress: f32,
    /// Alttaki yuvarlak düğmenin yeri.
    pub button: Slot,
    only: Option<usize>,
    query: String,
    sort: Sort,
    turned: bool,
    /// Uygulanan süzgeç: `None` hepsi, `Some(n)` grubun `n`. süzgeci, sondan sonrası "seçilenler".
    filter: Option<usize>,
    menu: Option<Menu>,
    /// Görünen satırlar ve neye göre dizildikleri; her karede baştan dizilmez.
    shown: Option<(Shown, Vec<usize>)>,
    ask: Option<Ask>,
    open: bool,
    log: bool,
    cleaned: Vec<(Icon, String, u64, usize)>,
    map: MapView,
}

const LEFT: f32 = 284.0;
const WIDE: f32 = 884.0;
const GAP: f32 = 12.0;

impl Flow {
    pub fn new(section: Section) -> Self {
        Self {
            section,
            stage: Stage::Intro,
            progress: 0.0,
            button: Slot::default(),
            only: None,
            query: String::new(),
            sort: Sort::default(),
            turned: false,
            filter: None,
            menu: None,
            shown: None,
            ask: None,
            open: false,
            log: false,
            cleaned: Vec::new(),
            map: MapView::default(),
        }
    }

    pub fn start_scan(&mut self) {
        self.stage = Stage::Scanning;
        self.progress = 0.0;
        if self.section.map.take().is_some() {
            self.section.groups.clear();
        }
        if self.section.summary {
            // Kartlar adlarıyla görünür, sonuçları tarama bitince gelir.
            self.section.groups.iter_mut().for_each(|g| g.items.clear());
        }
    }

    /// Tarama bitti; bulunanları sayfaya verir.
    pub fn scan_done(&mut self, groups: Vec<Group>) {
        self.section.groups = groups;
        self.show_results();
    }

    /// Disk haritası taraması bitti.
    pub fn map_done(&mut self, root: super::Node) {
        self.section.map = Some(root);
        self.map = MapView::default();
        self.show_results();
    }

    /// Haritadaki bir şey uygulamanın başka yerinde değişti. İşaretler ve açık olan klasör kalır.
    pub fn map_changed(&mut self, mut root: super::Node) {
        let mut tags = HashSet::new();
        if let Some(old) = &self.section.map {
            old.marked(&mut Vec::new(), &mut |way| tags.extend(way.last().map(|n| n.tag)));
        }
        root.mark(&tags);
        self.section.map = Some(root);
        self.map.forget_marks();
    }

    fn show_results(&mut self) {
        self.progress = 1.0;
        self.shown = None;
        self.filter = None;
        self.only = None;
        self.query.clear();
        let any = match &self.section.map {
            Some(m) => !m.children.is_empty(),
            None => self.section.groups.iter().any(|g| !g.items.is_empty()),
        };
        self.stage = if any { Stage::Results } else { Stage::Empty };
    }

    /// Şu an temizlenecek satırlar: (grup sırası, satır).
    pub fn targets(&self) -> Vec<(usize, &Item)> {
        let used = |i: usize, g: &Group| !g.opens && self.only.map_or(!self.section.summary || g.on, |o| o == i);
        self.section.groups.iter().enumerate().filter(|(i, g)| used(*i, g)).flat_map(|(i, g)| g.picked().map(move |it| (i, it))).collect()
    }

    /// Açılmak üzere seçilen satırların numaraları; işaretleri kalkar.
    pub fn take_openings(&mut self) -> Vec<usize> {
        let only = self.only;
        let groups = self.section.groups.iter_mut().enumerate().filter(|(i, g)| g.opens && only.is_none_or(|o| o == *i));
        groups.flat_map(|(_, g)| &mut g.items).filter_map(|it| std::mem::take(&mut it.picked).then_some(it.tag)).collect()
    }

    /// Temizlik bitti: seçilenler listeden çıkar, bitiş sayfası açılır.
    pub fn clean_done(&mut self) {
        let mut sums: Vec<(usize, u64, usize)> = Vec::new();
        let mut tags = HashSet::new();
        for (g, item) in self.targets() {
            tags.insert(item.tag);
            match sums.iter_mut().find(|s| s.0 == g) {
                Some(s) => {
                    s.1 += item.bytes;
                    s.2 += 1;
                }
                None => sums.push((g, item.bytes, 1)),
            }
        }
        self.cleaned = sums.iter().map(|(g, b, n)| (self.section.groups[*g].icon, self.section.groups[*g].name.clone(), *b, *n)).collect();
        for (g, _, _) in &sums {
            self.section.groups[*g].items.retain(|i| !i.picked);
        }
        if let Some(root) = &mut self.section.map {
            root.remove(&tags);
            self.map.forget_marks();
        }
        self.progress = 1.0;
        self.log = false;
        self.stage = Stage::Done;
    }

    /// Girişe döner.
    pub fn restart(&mut self) {
        self.stage = Stage::Intro;
        self.progress = 0.0;
        self.only = None;
        self.query.clear();
        self.cleaned.clear();
        self.map = MapView::default();
    }

    fn clean(&mut self, only: Option<usize>) -> Option<Event> {
        self.only = only;
        if self.targets().is_empty() {
            let any = |(i, g): (usize, &Group)| g.opens && if only == Some(i) { g.ready() } else { only.is_none() && g.picked().count() > 0 };
            return self.section.groups.iter().enumerate().any(any).then_some(Event::Open);
        }
        if self.section.confirm.is_some() {
            self.ask = Some(Ask::Clean);
            return None;
        }
        Some(self.begin_clean())
    }

    fn begin_clean(&mut self) -> Event {
        self.progress = 0.0;
        self.stage = Stage::Cleaning;
        Event::CleanStarted
    }

    /// Soru penceresinin yazıları: metin, onay düğmesi, vazgeç düğmesi.
    fn question(&self, ask: Ask, w: &Words) -> ([String; 2], String, &'static str) {
        let own = |t: [&str; 2]| t.map(str::to_owned);
        match ask {
            Ask::StopScan => (own(w.stop_scan), w.stop.into(), w.keep_going),
            Ask::StopClean => (own(w.stop_clean), w.stop.into(), w.keep_going),
            Ask::Reset => (own(w.reset), w.start_over.into(), w.cancel),
            Ask::Clean => {
                let targets = self.targets();
                let sum = amount(targets.iter().map(|t| t.1.bytes).sum(), targets.len(), &self.section.unit);
                let text = self.section.confirm.clone().unwrap_or_default();
                (text.map(|t| t.replace("{}", &sum)), self.section.verb.clone(), w.cancel)
            }
        }
    }

    /// Sayfayı çizer. `area` bütün penceredir; sol menüye yer bırakılır.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<Event> {
        let theme = self.section.theme;
        let mut event = None;
        self.button.veiled = self.ask.is_some() || (self.open && matches!(self.section.control, Some(Control::Options { .. })));
        if self.button.begin(area, self.ask.is_some() || self.open) {
            // Listenin dışına basmak listeyi kapatır.
            self.open = false;
        }
        // Aşama değişince içerik yumuşakça belirir.
        let stage_id = ui.id().with(("asama", std::mem::discriminant(&self.stage), theme.name));
        let last_id = ui.id().with("asama-son");
        let now = ui.input(|i| i.time);
        let (id, since) = ui.ctx().data(|d| d.get_temp::<(egui::Id, f64)>(last_id)).unwrap_or((stage_id, now - 1.0));
        let since = if id == stage_id { since } else { now };
        ui.ctx().data_mut(|d| d.insert_temp(last_id, (stage_id, since)));
        let t = ((now - since) / 0.25).clamp(0.0, 1.0) as f32;
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        // Pencere büyüyünce içerik ortada kalır.
        let extra = ((area.size() - vec2(PAGE[0], PAGE[1])) / 2.0).max(egui::Vec2::ZERO);
        let o = area.min + extra;
        ui.scope_builder(UiBuilder::new().max_rect(area).id_salt(("akis", theme.name)), |ui| {
            ui.set_opacity(0.15 + 0.85 * t);
            let mut p = Pen::new(ui, o, st, theme);
            event = match self.stage {
                Stage::Intro => self.intro(&mut p, area),
                Stage::Scanning if self.section.summary => self.cards(&mut p),
                Stage::Scanning => self.scanning(&mut p),
                Stage::Results if self.section.summary => self.cards(&mut p),
                Stage::Results if self.section.map.is_some() => self.results_map(&mut p),
                Stage::Results => self.results(&mut p),
                Stage::Review(i) => self.review(&mut p, i, area),
                Stage::Cleaning if self.section.summary => self.cards(&mut p),
                Stage::Cleaning => self.cleaning(&mut p),
                Stage::Done if self.section.summary && !self.log => self.cards(&mut p),
                Stage::Done => self.done(&mut p),
                Stage::Empty => self.empty(&mut p),
            };
        });
        if let Some(ask) = self.ask {
            let (text, yes, no) = self.question(ask, &st.words);
            if let Some(ok) = dialog(ui, area, st, &theme, [&text[0], &text[1]], [no, &yes]) {
                self.ask = None;
                if ok {
                    event = Some(match ask {
                        Ask::StopScan => Event::ScanStopped,
                        Ask::StopClean => Event::CleanStopped,
                        Ask::Reset => Event::Restarted,
                        Ask::Clean => self.begin_clean(),
                    });
                    match ask {
                        // Temizlik yarıda kalırsa sonuçlara dönülür.
                        Ask::StopClean => self.stage = Stage::Results,
                        Ask::Clean => {}
                        _ => self.restart(),
                    }
                }
            }
        }
        // Soru açıkken iş bittiyse soru anlamsızdır.
        if !matches!(
            (self.ask, self.stage),
            (Some(Ask::StopScan), Stage::Scanning)
                | (Some(Ask::StopClean), Stage::Cleaning)
                | (Some(Ask::Clean), Stage::Results | Stage::Review(_))
                | (Some(Ask::Reset), _)
        ) {
            self.ask = None;
        }
        let sheet = self.open && matches!(self.section.control, Some(Control::Options { .. }));
        self.button.end(self.ask.is_some() || sheet);
        event
    }

    /// Alttaki büyük yuvarlak düğme.
    fn round(&mut self, p: &mut Pen, label: &str, progress: Option<f32>, on: bool) -> bool {
        let st = p.st;
        self.button.draw(p, PAGE[0] / 2.0, label, progress, on, st)
    }

    fn over_button(&mut self, p: &mut Pen, ask: bool) -> Option<Event> {
        if p.button("bastan", 272.0, 20.0, p.st.words.start_over, Some(Icon::Back), Kind::Glass, true) {
            if ask {
                self.ask = Some(Ask::Reset);
            } else {
                self.restart();
                return Some(Event::Restarted);
            }
        }
        None
    }

    // ---- Giriş ----

    fn intro(&mut self, p: &mut Pen, area: Rect) -> Option<Event> {
        let mut event = None;
        let s = &self.section;
        p.hero(490.0, 350.0, 378.0, false);
        if let Some((icon, text)) = &s.caption {
            let w = p.width(text, p.st.r(15.0));
            p.icon(490.0 - w / 2.0 - 12.0, 527.0, 18.0, *icon, None);
            p.text(490.0 + 4.0, 526.0, Align2::CENTER_CENTER, text, p.st.r(15.0), faint(170));
        }
        // Metin bloğu dikeyde ortalanır; ölçüler özgün sayfadan.
        let lines = if p.width(&s.subtitle, p.st.r(18.0)) > 400.0 { 2.0 } else { 1.0 };
        let rows = s.features.len() as f32;
        let mut h = 52.0 + 24.0 * (lines - 1.0) + 67.0 + 52.0 * (rows - 1.0).max(0.0);
        h += match (&s.control, s.features.is_empty()) {
            (None, _) => 0.0,
            (Some(_), false) => 86.0,
            (Some(Control::Accounts { rows, .. }), true) => rows.len() as f32 * 64.0 + 20.0,
            (Some(_), true) => 20.0,
        };
        let mut y = 342.0 - h / 2.0;
        p.text(727.0, y, Align2::LEFT_CENTER, &s.title, p.st.l(42.0), WHITE);
        y += 52.0;
        p.wrapped(728.0, y - 12.0, 408.0, 2, 24.0, &s.subtitle, p.st.r(18.0), faint(178));
        y += 24.0 * (lines - 1.0) + 67.0;
        for (icon, name) in &s.features {
            p.badge(742.0, y, 28.0, &s.theme, *icon);
            p.text(776.0, y, Align2::LEFT_CENTER, name, p.st.b(16.0), WHITE);
            y += 52.0;
        }
        let y = if s.features.is_empty() { y - 28.0 } else { y + 34.0 - 21.0 };
        // Yapılmamış bölümde denetimler görünür ama basılmaz.
        let live = !s.soon;
        let sense = if live { Sense::click() } else { Sense::hover() };
        if self.round(p, if live { p.st.words.scan } else { p.st.words.soon }, None, live) {
            self.start_scan();
            return Some(Event::ScanStarted);
        }
        let opened = self.open;
        match &mut self.section.control {
            Some(Control::Picker { options, picked }) => {
                *picked = (*picked).min(options.len().saturating_sub(1));
                let Some((icon, name)) = options.get(*picked) else { return event };
                let r = p.rect(726.0, y, 252.0, 43.0);
                let resp = p.ui.interact(r, p.ui.id().with("secici"), sense);
                info(&resp, live, name);
                p.panel(r, 11.0, if resp.hovered() && live { 64 } else { 48 }, 40, 60);
                p.icon(750.0, y + 21.5, 24.0, *icon, Some(p.theme.accent));
                p.line(772.0, y + 21.5, 170.0, name, p.st.m(15.0), if live { WHITE } else { faint(150) });
                chevron(p, 958.0, y + 21.5);
                if live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open = !self.open;
                }
                if opened {
                    let away = p.ui.interact(area, p.ui.id().with("secici-disi"), Sense::click_and_drag()).clicked();
                    let h = options.len() as f32 * 38.0 + 12.0;
                    let top = y - h - 6.0;
                    let r = p.rect(726.0, top, 252.0, h);
                    panel(p.ui, r, 12.0, mixed(&p.theme, 0.7, 1.0), mixed(&p.theme, 0.45, 1.0), 80);
                    for (i, (icon, name)) in options.iter().enumerate() {
                        let yy = top + 6.0 + i as f32 * 38.0;
                        let r = p.rect(732.0, yy, 240.0, 38.0);
                        let resp = p.ui.interact(r, p.ui.id().with(("secenek", i)), Sense::click());
                        info(&resp, true, name);
                        if resp.hovered() || i == *picked {
                            p.panel(r, 8.0, 36, 30, 0);
                        }
                        p.icon(752.0, yy + 19.0, 20.0, *icon, Some(p.theme.accent));
                        p.line(772.0, yy + 19.0, 190.0, name, p.st.r(14.0), WHITE);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            *picked = i;
                            self.open = false;
                            event = Some(Event::ControlChanged);
                        }
                    }
                    if away || p.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.open = false;
                    }
                }
            }
            Some(Control::Options { label, rows }) => {
                if p.button("ayar", 726.0, y + 2.0, label, None, Kind::Glass, live) {
                    self.open = true;
                }
                if opened {
                    let away = p.veil(area, "ayar");
                    let h = 128.0 + rows.len() as f32 * 60.0;
                    let (w, x, top) = (480.0, 360.0, 360.0 - h / 2.0);
                    let r = p.rect(x, top, w, h);
                    p.ui.interact(r, p.ui.id().with("ayar-ici"), Sense::click_and_drag());
                    panel(p.ui, r, 18.0, mixed(&p.theme, 0.62, 1.0), mixed(&p.theme, 0.36, 1.0), 80);
                    p.text(x + 24.0, top + 34.0, Align2::LEFT_CENTER, label, p.st.b(18.0), WHITE);
                    for (i, (name, note, on)) in rows.iter_mut().enumerate() {
                        let yy = top + 62.0 + i as f32 * 60.0;
                        p.line(x + 58.0, yy + 18.0, w - 90.0, name, p.st.m(15.0), WHITE);
                        p.line(x + 58.0, yy + 38.0, w - 90.0, note, p.st.r(13.0), faint(165));
                        if p.check(("ayar", i), x + 34.0, yy + 20.0, *on as u8 as f32, name, true) {
                            *on = !*on;
                            event = Some(Event::ControlChanged);
                        }
                    }
                    let label = p.st.words.done;
                    let bw = p.button_width(label, None);
                    let shut = p.button("ayar-bitti", x + w - 24.0 - bw, top + h - 48.0, label, None, Kind::White, true);
                    if shut || away || p.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.open = false;
                    }
                }
            }
            Some(Control::Accounts { rows, picked, add }) => {
                let mut yy = y;
                for (i, (icon, kind, name)) in rows.iter().enumerate() {
                    let r = p.rect(726.0, yy, 400.0, 56.0);
                    let resp = p.ui.interact(r, p.ui.id().with(("hesap", i)), sense);
                    info(&resp, live, name);
                    p.panel(r, 12.0, if resp.hovered() { 48 } else { 34 }, 28, 60);
                    let m = p.o + vec2(754.0, yy + 28.0);
                    p.ui.painter().circle_stroke(m, 8.0, egui::Stroke::new(1.5_f32, faint(150)));
                    if i == *picked {
                        p.ui.painter().circle_filled(m, 5.0, WHITE);
                    }
                    p.icon(790.0, yy + 18.0, 17.0, *icon, Some(p.theme.accent));
                    p.line(804.0, yy + 18.0, 300.0, kind, p.st.r(14.0), faint(200));
                    p.line(782.0, yy + 38.0, 330.0, name, p.st.m(15.0), WHITE);
                    if live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && *picked != i {
                        *picked = i;
                        event = Some(Event::ControlChanged);
                    }
                    yy += 64.0;
                }
                if p.button("hesap-ekle", 726.0, yy + 16.0, add, Some(Icon::Plus), Kind::Glass, live) {
                    event = Some(Event::AddAccount);
                }
            }
            None => {}
        }
        event
    }

    // ---- Tarama ----

    fn scanning(&mut self, p: &mut Pen) -> Option<Event> {
        let cx = (SIDEBAR + PAGE[0]) / 2.0;
        // Görselin çevresinde dönen ışık noktaları.
        let t = p.ui.input(|i| i.time) as f32;
        for i in 0..14 {
            let k = i as f32;
            let a = t * (0.35 + 0.05 * (k * 1.7).sin()) + k * 0.449;
            let r = 176.0 + 18.0 * (t * 0.8 + k * 2.1).sin();
            let m = p.o + vec2(cx + r * 1.12 * a.cos(), 268.0 + r * 0.82 * a.sin());
            let glow = 0.5 + 0.5 * (t * 1.6 + k).sin();
            p.ui.painter().circle_filled(m, 5.0, faint((14.0 + 18.0 * glow) as u8));
            p.ui.painter().circle_filled(m, 2.0, faint((90.0 + 130.0 * glow) as u8));
        }
        p.hero(cx, 268.0, 340.0, true);
        p.text(cx, 474.0, Align2::CENTER_CENTER, &self.section.scan_title, p.st.l(32.0), WHITE);
        p.text(cx, 512.0, Align2::CENTER_CENTER, &self.section.scan_note, p.st.r(16.0), faint(170));
        p.ui.ctx().request_repaint();
        if self.round(p, p.st.words.stop, Some(self.progress), true) {
            self.ask = Some(Ask::StopScan);
        }
        None
    }

    // ---- Özet kartları (Akıllı Bakım) ----

    fn cards(&mut self, p: &mut Pen) -> Option<Event> {
        let (stage, w) = (self.stage, p.st.words.clone());
        let cx = (SIDEBAR + PAGE[0]) / 2.0;
        let title = match stage {
            Stage::Scanning => &self.section.scan_title,
            Stage::Results => &self.section.found,
            Stage::Cleaning => &self.section.clean_title,
            _ => &self.section.done_title,
        };
        p.text(cx, 84.0, Align2::CENTER_CENTER, title, p.st.l(28.0), WHITE);
        let n = self.section.groups.len();
        let mut open = None;
        let used: Vec<usize> = match stage {
            Stage::Cleaning => (0..n).filter(|i| self.section.groups[*i].on && self.section.groups[*i].picked().count() > 0).collect(),
            _ => (0..n).filter(|i| !self.section.groups[*i].soon).collect(),
        };
        for (i, r) in tiles(n, 124.0, 452.0).into_iter().enumerate() {
            let g = &mut self.section.groups[i];
            let theme = g.theme.unwrap_or(p.theme);
            let (x, y) = (r.left(), r.top());
            let at = used.iter().position(|u| *u == i);
            let part = at.map(|k| self.progress * used.len() as f32 - k as f32);
            let area = p.rect(x, y, r.width(), r.height());
            let live = matches!(part, Some(v) if (0.0..1.0).contains(&v)) && matches!(stage, Stage::Scanning | Stage::Cleaning);
            let c = |k: f32, a: f32| mixed(&theme, k, a);
            panel(p.ui, area, 28.0, c(1.2, 0.62), c(0.6, 0.52), if live { 130 } else { 60 });
            p.badge(x + 44.0, y + 46.0, 46.0, &theme, g.icon);
            p.line(x + 80.0, y + 46.0, r.width() - 130.0, &g.name, p.st.b(16.0), WHITE);
            let picked = g.picked().count();
            let value = amount(g.picked_bytes(), picked, g.unit_or(&self.section.unit));
            let (big, small, side) = match stage {
                _ if g.soon => (w.soon.into(), g.note.clone(), Some(0.0)),
                Stage::Scanning => match part.unwrap_or(0.0) {
                    v if v >= 1.0 && g.items.is_empty() => (w.finished.into(), String::new(), Some(1.0)),
                    v if v >= 1.0 => (value, String::new(), Some(1.0)),
                    v if v > 0.0 => (w.scanning.into(), String::new(), None),
                    _ => (w.waiting.into(), String::new(), Some(0.0)),
                },
                Stage::Cleaning => match part {
                    None => (w.skipped.into(), String::new(), Some(0.0)),
                    Some(v) if v >= 1.0 => (value, w.finished.into(), Some(1.0)),
                    Some(v) if v > 0.0 => (value, w.running.into(), Some(v)),
                    Some(_) => (value, w.waiting.into(), Some(0.0)),
                },
                Stage::Done => match self.cleaned.iter().find(|c| c.1 == g.name) {
                    Some(c) => (amount(c.2, c.3, g.unit_or(&self.section.unit)), w.finished.into(), Some(1.0)),
                    None => (w.skipped.into(), String::new(), Some(0.0)),
                },
                _ if g.items.is_empty() => (w.finished.into(), g.note.clone(), Some(1.0)),
                _ => (value, g.note.clone(), Some(0.0)),
            };
            let word = !big.starts_with(|c: char| c.is_ascii_digit());
            let ink = if word { faint(150) } else { WHITE };
            p.line(x + 26.0, y + 106.0, r.width() - 50.0, &big, p.st.l(if word { 24.0 } else { 34.0 }), ink);
            p.wrapped(x + 26.0, y + 132.0, r.width() - 52.0, 2, 20.0, &small, p.st.r(14.0), faint(170));
            let (rx, ry) = (r.right() - 34.0, y + 46.0);
            match (stage, side) {
                _ if g.soon => {}
                (Stage::Results, _) => {
                    let any = picked > 0;
                    if p.check(("kart", i), rx, ry, (g.on && any) as u8 as f32, &g.name, any) {
                        g.on = !g.on;
                    }
                    if !g.items.is_empty() {
                        let bw = p.button_width(w.review, None);
                        if p.button(("incele", i), r.right() - 22.0 - bw, r.bottom() - 48.0, w.review, None, Kind::Glass, true) {
                            open = Some(i);
                        }
                    }
                }
                (_, Some(v)) if v >= 1.0 => tick(p, rx, ry),
                (_, v) => p.ring(rx, ry, v),
            }
        }
        if let Some(i) = open {
            self.query.clear();
            self.stage = Stage::Review(i);
            return None;
        }
        match stage {
            Stage::Scanning => {
                p.ui.ctx().request_repaint();
                if self.round(p, w.stop, Some(self.progress), true) {
                    self.ask = Some(Ask::StopScan);
                }
            }
            Stage::Results => {
                let any = !self.targets().is_empty();
                if self.round(p, w.run, None, any) {
                    return self.clean(None);
                }
                return self.over_button(p, true);
            }
            Stage::Cleaning => {
                if self.round(p, w.stop, Some(self.progress), true) {
                    self.ask = Some(Ask::StopClean);
                }
            }
            _ => {
                if self.round(p, w.done, None, true) {
                    self.restart();
                    return Some(Event::Restarted);
                }
                let bw = p.button_width(w.show_log, None);
                if p.button("kayit", 1168.0 - bw, 84.0 - 15.0, w.show_log, None, Kind::Glass, true) {
                    self.log = true;
                }
            }
        }
        None
    }

    // ---- Sonuçlar ----

    fn results(&mut self, p: &mut Pen) -> Option<Event> {
        let cx = (SIDEBAR + PAGE[0]) / 2.0;
        let bytes: u64 = self.section.groups.iter().map(Group::bytes).sum();
        let count: usize = self.section.groups.iter().map(|g| g.items.len()).sum();
        let title = self.section.found.replace("{}", &amount(bytes, count, &self.section.unit));
        p.text(cx, 106.0, Align2::CENTER_CENTER, &title, p.st.l(30.0), WHITE);
        let bw = p.button_width(&self.section.review_all, None);
        let mut open = p.button("hepsi", cx - bw / 2.0, 142.0, &self.section.review_all, None, Kind::Glass, true).then_some(0);
        let mut direct = None;
        let shown: Vec<usize> = (0..self.section.groups.len()).filter(|i| !self.section.groups[*i].items.is_empty()).collect();
        for (r, i) in tiles(shown.len(), 200.0, 476.0).into_iter().zip(shown) {
            let g = &self.section.groups[i];
            let theme = g.theme.unwrap_or(p.theme);
            let (x, y) = (r.left(), r.top());
            let area = p.rect(x, y, r.width(), r.height());
            p.panel(area, 28.0, 34, 18, 66);
            p.badge(x + 46.0, y + 48.0, 48.0, &theme, g.icon);
            let total = amount(g.bytes(), g.items.len(), g.unit_or(&self.section.unit));
            p.line(x + 84.0, y + 37.0, r.width() - 106.0, &g.name, p.st.b(17.0), WHITE);
            p.line(x + 84.0, y + 60.0, r.width() - 106.0, &total, p.st.r(15.0), faint(200));
            p.wrapped(x + 24.0, y + 90.0, r.width() - 48.0, 3, 20.0, &g.note, p.st.r(14.0), faint(170));
            let by = r.bottom() - 48.0;
            let mut bx = r.right() - 22.0;
            let ready = g.ready();
            if !g.verb.is_empty() {
                bx -= p.button_width(&g.verb, None);
                if p.button(("dogrudan", i), bx, by, &g.verb, None, Kind::White, ready) {
                    direct = Some(i);
                }
                bx -= 10.0;
            }
            bx -= p.button_width(p.st.words.review, None);
            if p.button(("ac", i), bx, by, p.st.words.review, None, Kind::Glass, true) {
                open = Some(i);
            }
        }
        if let Some(i) = direct {
            return self.clean(Some(i));
        }
        if let Some(i) = open {
            self.query.clear();
            self.stage = Stage::Review(i);
        }
        self.over_button(p, true)
    }

    fn results_map(&mut self, p: &mut Pen) -> Option<Event> {
        let Some(root) = &mut self.section.map else { return None };
        match self.map.show(p, root) {
            Some(Act::Reveal(tag)) => return Some(Event::Reveal(tag)),
            Some(Act::Review) => {
                let mut items = Vec::new();
                root.marked(&mut Vec::new(), &mut |way| {
                    let [.., parent, n] = way else { return };
                    let mut item = Item::new(&*n.name, &*parent.name, n.size());
                    item.tag = n.tag;
                    item.tip = way.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(" › ");
                    items.push(item);
                });
                items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
                self.section.groups = vec![Group::new(Icon::Folder, p.st.words.selected, "", "", items)];
                self.query.clear();
                self.stage = Stage::Review(0);
            }
            None => {}
        }
        self.over_button(p, true)
    }

    /// İncelemede bırakılanlar haritada da bırakılır.
    fn back_to_map(&mut self) {
        if let Some(root) = &mut self.section.map {
            root.unmark(&self.section.groups.iter().flat_map(|g| &g.items).filter(|i| !i.picked).map(|i| i.tag).collect());
            self.section.groups.clear();
            self.map.forget_marks();
        }
    }

    // ---- İnceleme ----

    fn review(&mut self, p: &mut Pen, open: usize, area: Rect) -> Option<Event> {
        let w = p.st.words.clone();
        let open = open.min(self.section.groups.len().saturating_sub(1));
        if self.section.groups.is_empty() {
            self.stage = Stage::Results;
            return None;
        }
        let r = p.rect(LEFT - 16.0, 64.0, WIDE + 32.0, 636.0);
        panel(p.ui, r, 20.0, mixed(&p.theme, 0.55, 0.50), mixed(&p.theme, 0.25, 0.62), 60);
        let back = p.button("geri", 272.0, 20.0, w.back, Some(Icon::Back), Kind::Glass, true);
        p.text(LEFT + 6.0, 98.0, Align2::LEFT_CENTER, &self.section.title, p.st.l(26.0), WHITE);
        p.search(938.0, 79.0, 230.0, &mut self.query);
        let line = |p: &Pen, x: f32, y: f32, w: f32, h: f32| {
            p.ui.painter().rect_filled(p.rect(x, y, w, h), 0.0, faint(26));
        };
        line(p, LEFT - 16.0, 130.0, WIDE + 32.0, 1.0);
        line(p, 556.0, 131.0, 1.0, 505.0);
        line(p, LEFT - 16.0, 636.0, WIDE + 32.0, 1.0);

        // Sol sütun: gruplar.
        let mut go = open;
        let list = p.rect(LEFT - 10.0, 140.0, 276.0, 488.0);
        let (o, st, theme) = (p.o, p.st, p.theme);
        let section = &mut self.section;
        p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("gruplar"), |ui| {
            ScrollArea::vertical().id_salt("gruplar").auto_shrink(false).show(ui, |ui| {
                for (i, g) in section.groups.iter_mut().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(262.0, 52.0), Sense::click());
                    ui.add_space(-1.0);
                    info(&resp, true, &g.name);
                    let mut p = Pen::new(ui, o, st, theme);
                    let (x, y) = (rect.left() - o.x, rect.top() - o.y);
                    if i == open {
                        p.panel(rect, 12.0, 44, 30, 60);
                    } else if resp.hovered() {
                        p.panel(rect, 12.0, 20, 14, 0);
                    }
                    let n = g.picked().count();
                    let free = g.free();
                    let state = if n == 0 {
                        0.0
                    } else if n == free {
                        1.0
                    } else {
                        0.5
                    };
                    if p.check(("grup", i), x + 20.0, y + 26.0, state, &g.name, free > 0) {
                        g.items.iter_mut().for_each(|it| it.picked = n < free && !it.locked);
                    }
                    p.badge(x + 52.0, y + 26.0, 28.0, &g.theme.unwrap_or(theme), g.icon);
                    p.line(x + 76.0, y + 17.0, 178.0, &g.name, st.m(14.0), WHITE);
                    let total = amount(g.bytes(), g.items.len(), g.unit_or(&section.unit));
                    p.line(x + 76.0, y + 36.0, 178.0, &total, st.r(12.5), faint(160));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = i;
                    }
                }
            });
        });

        // Sağ sütun: satırlar.
        let g = &mut section.groups[open];
        p.line(576.0, 157.0, 560.0, &g.name, p.st.b(17.0), WHITE);
        let mut y = 176.0;
        if !g.note.is_empty() {
            y += p.wrapped(576.0, 172.0, 580.0, 2, 19.0, &g.note, p.st.r(13.5), faint(165)) + 4.0;
        }
        let tools = y;
        y += 40.0;
        // Süzgeç, "seçilenler"den sonra bitmeyen gruba geçince düşer.
        self.filter = self.filter.filter(|f| *f <= g.filters.len());
        let q = self.query.trim().to_lowercase();
        let key: Shown = (open, self.sort, self.turned, self.filter, q.clone(), g.items.len(), g.bytes());
        if self.shown.as_ref().is_none_or(|s| s.0 != key) {
            let filter = self.filter;
            let last = g.filters.len();
            let fits = |it: &Item| match filter {
                None => true,
                Some(f) if f == last => it.picked,
                Some(f) => it.fits >> f & 1 == 1,
            };
            let found = order(&g.items, self.sort, self.turned, |it| fits(it) && (q.is_empty() || it.name.to_lowercase().contains(&q)));
            self.shown = Some((key, found));
        }
        let order: &[usize] = self.shown.as_ref().map_or(&[], |s| &s.1);
        let mut x = 576.0;
        // Düğmeler yalnızca görünen satırlara dokunur.
        for (i, label) in [w.smart, w.all, w.none].into_iter().enumerate() {
            if p.button(("sec", i), x, tools, label, None, Kind::Glass, g.free() > 0) {
                for k in order {
                    let it = &mut g.items[*k];
                    it.picked = !it.locked && (i == 1 || (i == 0 && it.smart));
                }
            }
            x += p.button_width(label, None) + 8.0;
        }
        let sort = match self.sort {
            Sort::Size => w.by_size,
            Sort::Name => w.by_name,
            Sort::Date => w.by_date,
        };
        let sort = format!("{sort} {}", if self.turned { "↑" } else { "↓" });
        let right = 1160.0 - p.button_width(&sort, None);
        if p.button("sirala", right, tools, &sort, None, Kind::Glass, true) {
            self.menu = Some(Menu::Sort);
        }
        let picked_filter = match self.filter {
            None => w.everything,
            Some(f) => g.filters.get(f).map_or(w.selected, |f| f[1].as_str()),
        };
        let filter_x = right - 8.0 - p.button_width(picked_filter, None);
        if g.items.len() > 1 && p.button("suz", filter_x, tools, picked_filter, None, Kind::Glass, true) {
            self.menu = Some(Menu::Filter);
        }
        if order.is_empty() {
            let text = if q.is_empty() && self.filter.is_none() { &section.empty_title } else { w.nothing };
            p.text(866.0, 400.0, Align2::CENTER_CENTER, text, p.st.r(15.0), faint(150));
        }
        let list = p.rect(566.0, y, 612.0, 628.0 - y);
        let icon = g.icon;
        let mut asked = None;
        // Açık listenin altındaki satırlara basılmaz.
        let busy = self.menu.is_some() || self.ask.is_some();
        p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("satirlar"), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt(("satirlar", open)).auto_shrink(false).show_rows(ui, 44.0, order.len(), |ui, range| {
                for k in range {
                    let i = order[k];
                    let it = &mut g.items[i];
                    let (rect, resp) = ui.allocate_exact_size(vec2(598.0, 44.0), Sense::click());
                    let mut p = Pen::new(ui, o, st, theme);
                    let (x, y) = (rect.left() - o.x, rect.top() - o.y);
                    if resp.hovered() {
                        p.panel(rect, 10.0, 22, 16, 0);
                    }
                    let hit = p.check(("satir", open, i), x + 20.0, y + 22.0, it.picked as u8 as f32, &it.name, !it.locked);
                    if (hit || resp.clicked()) && !it.locked {
                        it.picked = !it.picked;
                    }
                    let left = match it.picture {
                        Some(picture) => {
                            p.photo(x + 51.0, y + 22.0, 32.0, picture);
                            76.0
                        }
                        None => {
                            p.icon(x + 50.0, y + 22.0, 22.0, icon, None);
                            70.0
                        }
                    };
                    let side = if it.bytes > 0 { 90.0 } else { 0.0 };
                    let dw = p.width(&it.detail, st.r(13.0)).min(210.0);
                    p.line(x + left, y + 22.0, 598.0 - left - side - dw - 26.0, &it.name, st.r(14.5), WHITE);
                    p.line(x + 590.0 - side - dw, y + 22.0, dw + 2.0, &it.detail, st.r(13.0), faint(150));
                    if it.bytes > 0 {
                        p.text(x + 590.0, y + 22.0, Align2::RIGHT_CENTER, &size_text(it.bytes), st.m(14.0), WHITE);
                    }
                    p.ui.painter().rect_filled(p.rect(x + 10.0, y + 43.0, 578.0, 1.0), 0.0, faint(12));
                    // Finder'daki gibi: üstündeyken boşluk tuşu göz atar.
                    if resp.hovered() && !it.no_file && !busy && !p.ui.ctx().wants_keyboard_input() && p.ui.input(|i| i.key_pressed(egui::Key::Space)) {
                        asked = Some(Event::Look(it.tag));
                    }
                    resp.context_menu(|ui| {
                        let mut line = |ui: &mut Ui, on: bool, text: &str, event: Option<Event>| {
                            if on && ui.button(text).clicked() {
                                asked = event.or(asked);
                                ui.close();
                                return true;
                            }
                            false
                        };
                        let file = !it.no_file && !it.tip.is_empty();
                        line(ui, file, st.words.reveal, Some(Event::Reveal(it.tag)));
                        line(ui, file, st.words.open, Some(Event::Launch(it.tag)));
                        line(ui, file, st.words.look, Some(Event::Look(it.tag)));
                        if line(ui, !it.locked, if it.picked { st.words.unpick } else { st.words.pick }, None) {
                            it.picked = !it.picked;
                        }
                        line(ui, it.ignorable, st.words.ignore, Some(Event::Ignore(it.tag)));
                    });
                    if !it.tip.is_empty() {
                        resp.on_hover_text(&it.tip);
                    }
                }
            });
        });
        let closed = match self.menu {
            None => false,
            Some(Menu::Sort) => {
                let kinds = [(Sort::Size, w.by_size), (Sort::Name, w.by_name), (Sort::Date, w.by_date)];
                let dated = g.items.iter().any(|it| it.date.is_some());
                let rows: Vec<_> = kinds.iter().take(if dated { 3 } else { 2 }).map(|(s, name)| ("", *name, *s == self.sort)).collect();
                let hit = p.menu(area, "sira-listesi", 1160.0 - 190.0, tools + 36.0, 190.0, &rows);
                if let Some((s, _)) = hit.flatten().and_then(|i| kinds.get(i)) {
                    // Aynısına yeniden basmak sırayı ters çevirir.
                    self.turned = *s == self.sort && !self.turned;
                    self.sort = *s;
                }
                hit.is_some()
            }
            Some(Menu::Filter) => {
                let mut rows = vec![("", w.everything, self.filter.is_none()), ("", w.selected, self.filter == Some(g.filters.len()))];
                let mut title = "";
                for (i, [head, name]) in g.filters.iter().enumerate() {
                    rows.push((if head == title { "" } else { head }, name, self.filter == Some(i)));
                    title = head;
                }
                let hit = p.menu(area, "suzgec-listesi", 1160.0 - 260.0, tools + 36.0, 230.0, &rows);
                if let Some(i) = hit.flatten() {
                    self.shown = None;
                    self.filter = match i {
                        0 => None,
                        1 => Some(g.filters.len()),
                        i => Some(i - 2),
                    };
                }
                hit.is_some()
            }
        };
        let menu = self.menu.is_some();
        if closed {
            self.menu = None;
        }

        // Alt şerit.
        let n: usize = section.groups.iter().map(|g| g.picked().count()).sum();
        let bytes: u64 = section.groups.iter().map(Group::picked_bytes).sum();
        let mut text = format!("{}: ", w.selected);
        if bytes > 0 {
            text += &format!("{}  ·  ", size_text(bytes));
        }
        text += &format!("{n} {}", section.unit);
        p.text(LEFT + 6.0, 668.0, Align2::LEFT_CENTER, &text, p.st.m(15.0), WHITE);
        let summary = section.summary;
        let label = if summary { w.done.to_owned() } else { section.verb.clone() };
        let bw = p.button_width(&label, None);
        let act = p.button("ana", 1168.0 - bw, 653.0, &label, None, Kind::Accent, summary || n > 0);
        if go != open {
            self.stage = Stage::Review(go);
            self.filter = None;
        }
        let esc = self.ask.is_none() && !menu && p.ui.input(|i| i.key_pressed(egui::Key::Escape));
        if asked.is_some() {
            return asked;
        }
        if act && !summary {
            return self.clean(None);
        }
        if back || act || esc {
            self.query.clear();
            (self.filter, self.menu) = (None, None);
            self.back_to_map();
            self.stage = Stage::Results;
        }
        None
    }

    // ---- Temizlik ----

    fn cleaning(&mut self, p: &mut Pen) -> Option<Event> {
        p.hero(490.0, 350.0, 378.0, true);
        let mut sums: Vec<(usize, u64, usize)> = Vec::new();
        for (g, it) in self.targets() {
            match sums.iter_mut().find(|s| s.0 == g) {
                Some(s) => {
                    s.1 += it.bytes;
                    s.2 += 1;
                }
                None => sums.push((g, it.bytes, 1)),
            }
        }
        let n = sums.len() as f32;
        let top = 342.0 - (60.0 + n * 52.0) / 2.0;
        p.wrapped(727.0, top - 24.0, 440.0, 2, 38.0, &self.section.clean_title, p.st.l(32.0), WHITE);
        for (k, (g, b, c)) in sums.iter().enumerate() {
            let g = &self.section.groups[*g];
            let y = top + 74.0 + k as f32 * 52.0;
            let v = self.progress * n - k as f32;
            let on = v > 0.0;
            p.badge(742.0, y, 28.0, &g.theme.unwrap_or(p.theme), g.icon);
            p.line(772.0, y, 190.0, &g.name, p.st.m(16.0), if on { WHITE } else { faint(150) });
            p.text(1100.0, y, Align2::RIGHT_CENTER, &amount(*b, *c, g.unit_or(&self.section.unit)), p.st.r(15.0), faint(if on { 200 } else { 120 }));
            if v >= 1.0 {
                tick(p, 1128.0, y);
            } else {
                p.ring(1128.0, y, Some(v.max(0.0)));
            }
        }
        if self.round(p, p.st.words.stop, Some(self.progress), true) {
            self.ask = Some(Ask::StopClean);
        }
        None
    }

    // ---- Bitiş ----

    fn done(&mut self, p: &mut Pen) -> Option<Event> {
        let w = p.st.words.clone();
        p.hero(490.0, 350.0, 378.0, false);
        // Görselin köşesindeki onay rozeti.
        let green = Theme::GREEN;
        p.badge(612.0, 452.0, 64.0, &green, Icon::Check);
        let bytes: u64 = self.cleaned.iter().map(|c| c.2).sum();
        let count: usize = self.cleaned.iter().map(|c| c.3).sum();
        let x = 727.0;
        let top = if self.log { 176.0 } else { 262.0 };
        p.text(x, top, Align2::LEFT_CENTER, &self.section.done_title, p.st.l(34.0), WHITE);
        p.text(x, top + 56.0, Align2::LEFT_CENTER, &amount(bytes, count, &self.section.unit), p.st.m(26.0), crate::widgets::color(p.theme.accent));
        p.text(x, top + 88.0, Align2::LEFT_CENTER, &self.section.done_note, p.st.r(17.0), faint(178));
        let left = match &self.section.map {
            Some(m) => !m.children.is_empty(),
            None => self.section.groups.iter().any(|g| !g.items.is_empty()),
        };
        let mut bx = x;
        let mut rest = false;
        if left {
            rest = p.button("kalan", bx, top + 118.0, w.review_rest, None, Kind::White, true);
            bx += p.button_width(w.review_rest, None) + 10.0;
        }
        let label = if self.log { w.hide_log } else { w.show_log };
        if p.button("kayit", bx, top + 118.0, label, None, Kind::Glass, true) {
            self.log = !self.log;
        }
        if self.log {
            let h = self.cleaned.len() as f32 * 44.0 + 16.0;
            let r = p.rect(x, top + 166.0, 400.0, h);
            p.panel(r, 16.0, 30, 18, 60);
            for (i, (icon, name, b, n)) in self.cleaned.iter().enumerate() {
                let y = top + 196.0 + i as f32 * 44.0;
                p.icon(x + 26.0, y, 22.0, *icon, None);
                p.line(x + 48.0, y, 210.0, name, p.st.r(14.5), WHITE);
                p.text(x + 350.0, y, Align2::RIGHT_CENTER, &amount(*b, *n, &self.section.unit), p.st.m(14.0), WHITE);
                tick(p, x + 374.0, y);
            }
        }
        if rest {
            self.only = None;
            // Haritada kalanlar yerlerinde durur; kaldırılamayanlar önce nedeniyle görünür.
            let failed = self.section.map.is_some() && self.section.groups.iter().any(|g| !g.items.is_empty());
            self.stage = if failed { Stage::Review(0) } else { Stage::Results };
            return None;
        }
        if self.round(p, w.done, None, true) {
            self.restart();
            return Some(Event::Restarted);
        }
        None
    }

    // ---- Boş sonuç ----

    fn empty(&mut self, p: &mut Pen) -> Option<Event> {
        let cx = (SIDEBAR + PAGE[0]) / 2.0;
        p.hero(cx, 268.0, 340.0, false);
        p.badge(cx + 110.0, 358.0, 60.0, &Theme::GREEN, Icon::Check);
        p.text(cx, 474.0, Align2::CENTER_CENTER, &self.section.empty_title, p.st.l(32.0), WHITE);
        p.text(cx, 512.0, Align2::CENTER_CENTER, &self.section.empty_note, p.st.r(16.0), faint(170));
        if self.round(p, p.st.words.done, None, true) {
            self.restart();
            return Some(Event::Restarted);
        }
        None
    }
}

impl Group {
    /// Grubun kendi birimi yoksa bölümünki.
    fn unit_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.unit.is_empty() {
            fallback
        } else {
            &self.unit
        }
    }
}

/// `n` kartı iki satıra kadar dizer.
fn tiles(n: usize, top: f32, height: f32) -> Vec<Rect> {
    let rows: &[usize] = match n {
        0 => &[],
        1 => &[1],
        2 => &[2],
        3 => &[3],
        4 => &[2, 2],
        5 => &[3, 2],
        _ => &[3, 3],
    };
    let count = rows.len().max(1) as f32;
    // Tek satırlık sonuçta kartlar bütün yüksekliğe uzamasın.
    let h = ((height - GAP * (count - 1.0)) / count).min(250.0);
    let y0 = top + (height - h * count - GAP * (count - 1.0)) / if count > 1.0 { 2.0 } else { 3.0 };
    let mut out = Vec::new();
    for (j, cols) in rows.iter().enumerate() {
        let w = ((WIDE - GAP * (*cols as f32 - 1.0)) / *cols as f32).min(520.0);
        let used = w * *cols as f32 + GAP * (*cols as f32 - 1.0);
        for i in 0..*cols {
            let min = pos2(LEFT + (WIDE - used) / 2.0 + i as f32 * (w + GAP), y0 + j as f32 * (h + GAP));
            out.push(Rect::from_min_size(min, vec2(w, h)));
        }
    }
    out.truncate(n);
    out
}

fn tick(p: &Pen, x: f32, y: f32) {
    let m = p.o + vec2(x, y);
    let g = p.ui.painter();
    g.circle_filled(m, 10.0, Color32::from_rgb(72, 190, 104));
    let v = vec![m + vec2(-4.4, 0.4), m + vec2(-1.2, 3.6), m + vec2(4.6, -3.4)];
    g.add(egui::Shape::line(v, egui::Stroke::new(2.0_f32, WHITE)));
}

fn chevron(p: &Pen, x: f32, y: f32) {
    let m = p.o + vec2(x, y);
    let v = vec![m + vec2(-4.5, -2.2), m + vec2(0.0, 2.4), m + vec2(4.5, -2.2)];
    p.ui.painter().add(egui::Shape::line(v, egui::Stroke::new(1.6_f32, faint(200))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow() -> Flow {
        let mut s = Section::new(Theme::GREEN, "T", "");
        s.groups = vec![
            Group::new(Icon::Trash, "A", "", "Sil", vec![Item::new("a", "", 10), Item::new("b", "", 20).unpicked()]),
            Group::new(Icon::Mail, "B", "", "Sil", vec![Item::new("c", "", 5)]),
        ];
        Flow::new(s)
    }

    #[test]
    fn cleaning_removes_only_picked_items() {
        let mut f = flow();
        f.start_scan();
        let g = f.section.groups.clone();
        f.scan_done(g);
        assert_eq!(f.stage, Stage::Results);
        assert_eq!(f.clean(Some(0)), Some(Event::CleanStarted));
        assert_eq!(f.targets().len(), 1);
        f.clean_done();
        assert_eq!(f.stage, Stage::Done);
        assert_eq!(f.section.groups[0].items.len(), 1);
        assert_eq!(f.section.groups[1].items.len(), 1);
        assert_eq!(f.cleaned, vec![(Icon::Trash, "A".to_string(), 10, 1)]);
    }

    #[test]
    fn rows_that_open_are_not_cleaned() {
        let mut f = flow();
        f.section.confirm = Some(["Sil?".into(), String::new()]);
        f.section.groups[1].opens = true;
        f.section.groups[1].items[0].tag = 7;
        f.stage = Stage::Results;
        // Yalnızca açılacaklar: soru sorulmaz.
        assert_eq!(f.clean(Some(1)), Some(Event::Open));
        assert!(f.ask.is_none() && f.stage == Stage::Results);
        assert_eq!((f.take_openings(), f.take_openings()), (vec![7], vec![]));
        // İkisi birden: önce sorulur, temizliğe yalnızca silinecekler girer.
        f.section.groups[1].items[0].picked = true;
        assert_eq!(f.clean(None), None);
        assert!(f.ask.is_some());
        assert_eq!(f.targets().iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0]);
        assert_eq!(f.take_openings(), [7]);
        // Yalnızca gösterilen satırlar: kartın düğmesi yine açar, ana düğme açmaz.
        f.section.groups[0].items.iter_mut().for_each(|i| i.picked = false);
        f.section.groups[1].items[0].locked = true;
        assert!(f.section.groups[1].ready() && !f.section.groups[0].ready());
        assert_eq!((f.clean(Some(1)), f.clean(None)), (Some(Event::Open), None));
    }

    #[test]
    fn a_section_with_a_question_does_not_start_by_itself() {
        let mut f = flow();
        f.section.confirm = Some(["{} silinsin mi?".into(), String::new()]);
        f.stage = Stage::Results;
        assert_eq!(f.clean(None), None);
        assert_eq!(f.stage, Stage::Results);
        assert_eq!(f.question(Ask::Clean, &Words::default()).0[0], "15 B silinsin mi?");
        assert_eq!(f.begin_clean(), Event::CleanStarted);
        assert_eq!(f.stage, Stage::Cleaning);
    }

    #[test]
    fn rows_are_sorted_and_filtered() {
        let item = |name: &str, bytes, date, set| {
            let mut it = Item::new(name, "", bytes);
            (it.date, it.set) = (date, set);
            it
        };
        let mut items = vec![item("b", 5, Some(3), 0), item("Kalan", 0, None, 1), item("c", 4, Some(9), 1), item("d", 4, Some(1), 1), item("A", 6, None, 0)];
        items[1].locked = true;
        let all = |_: &Item| true;
        // Takımın boyutu 8'dir; dağılmaz ve kalan üstte durur.
        assert_eq!(order(&items, Sort::Size, false, all), [1, 2, 3, 4, 0]);
        assert_eq!(order(&items, Sort::Size, true, all), [0, 4, 1, 2, 3]);
        assert_eq!(order(&items, Sort::Name, false, all), [4, 0, 1, 2, 3]);
        assert_eq!(order(&items, Sort::Date, false, all), [1, 2, 3, 0, 4]);
        assert_eq!(order(&items, Sort::Size, false, |it| it.name == "d"), [1, 3]);
        assert_eq!(order(&items, Sort::Size, false, |it| it.name == "yok"), [0; 0]);
    }

    #[test]
    fn nothing_picked_means_nothing_to_clean() {
        let mut f = flow();
        f.section.groups.iter_mut().flat_map(|g| &mut g.items).for_each(|i| i.picked = false);
        assert_eq!(f.clean(None), None);
        f.scan_done(vec![]);
        assert_eq!(f.stage, Stage::Empty);
    }

    #[test]
    fn summary_skips_switched_off_cards() {
        let mut f = flow();
        f.section.summary = true;
        f.section.groups[0].on = false;
        assert_eq!(f.targets().iter().map(|t| t.0).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn tiles_stay_inside_and_apart() {
        for n in 0..=6 {
            let t = tiles(n, 200.0, 476.0);
            assert_eq!(t.len(), n);
            for (i, a) in t.iter().enumerate() {
                assert!(a.left() >= LEFT - 0.1 && a.right() <= LEFT + WIDE + 0.1 && a.bottom() <= 676.1);
                assert!(t[..i].iter().all(|b| !a.shrink(1.0).intersects(*b)));
            }
        }
    }
}
