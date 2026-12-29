//! Bir bölümün baştan sona akışı.

use super::ask::{dialog, Answer, Opener};
use super::data::{amount, Control, Group, Item, Section};
use super::kit::{faint, mixed, panel, Kind, Pen, Style, Words, WHITE};
use super::manager::Manager;
use super::map::{Act, MapView};
use super::slot::Slot;
use super::{PAGE, SIDEBAR};
use crate::widgets::info;
use crate::{Icon, Theme};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Ui, UiBuilder};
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
    /// Sonuçların neden eksik olduğunu söyleyen satırın düğmesi.
    Hint,
    /// Satır klasöründe gösterilsin; sayı, satırın [`Item::tag`] değeri.
    Reveal(usize),
    /// Satır kendi uygulamasında açılsın.
    Launch(usize),
    /// Satıra göz atılsın.
    Look(usize),
    /// Klasör satırının içi açılsın ya da kapansın.
    Inside(usize),
    /// Satırın dosya bilgileri gösterilsin.
    Info(usize),
    /// Grubun seçim seçeneklerinden biri: grubun ve seçeneğin sırası ([`Group::sides`]).
    Side(usize, usize),
    /// Temizlik sorusu açıldı. Önce kapanması iyi olan uygulamalar [`Flow::apps`] ile verilir.
    Asked,
    /// Sorudaki uygulamalardan bu sıradaki kapansın; `None` hepsi.
    Quit(Option<usize>),
    /// Satır bundan sonra görünmesin.
    Ignore(usize),
    /// Satırın sağ tık seçeneklerinden biri: satırın numarası ve seçeneğin sırası.
    Choose(usize, usize),
    /// Açılacak satırlar seçildi; [`Flow::take_openings`] numaralarını verir. Temizlik başlarken de bakılmalı.
    Open,
    /// Biten temizlik geri alınsın.
    PutBack,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ask {
    StopScan,
    StopClean,
    Reset,
    Clean,
}

/// Bölüm sayfalarını yöneten durum.
pub struct Flow {
    pub section: Section,
    pub stage: Stage,
    /// Tarama ya da temizlik ilerlemesi, 0..1.
    pub progress: f32,
    /// Özet sayfası taranırken ya da temizlenirken sıradaki kart.
    pub turn: usize,
    /// Temizlikte her bölümün ne kadarı bitti. Boşsa bölümler sırayla gidiyor sayılır.
    shares: Vec<(usize, f32)>,
    /// Denenip de yapılamayanlar: bölüm ve kaç tane.
    pub missed: Vec<(usize, usize)>,
    /// O sırada bakılan şeyin adı.
    pub sight: String,
    /// Alttaki yuvarlak düğmenin yeri.
    pub button: Slot,
    only: Option<usize>,
    pub(super) manager: Manager,
    pub(super) ask: Option<Ask>,
    /// Temizlik sorusunun altında duran açık uygulamalar.
    pub apps: Vec<Opener>,
    /// Bitiş sayfasında temizliği geri alan düğme olsun mu?
    pub undo: bool,
    open: bool,
    pub(super) log: bool,
    pub(super) cleaned: Vec<(Icon, String, u64, usize)>,
    pub(super) map: MapView,
}

/// Kartların durduğu yer: menü simgelere daralınca yanında kalan alan.
pub(super) const LEFT: f32 = 110.0;
pub(super) const WIDE: f32 = 1060.0;
pub(super) const GAP: f32 = 16.0;
/// Özet kartının köşe yarıçapı.
pub(super) const CORNER: f32 = 22.0;

impl Flow {
    pub fn new(section: Section) -> Self {
        Self {
            section,
            stage: Stage::Intro,
            progress: 0.0,
            turn: 0,
            shares: Vec::new(),
            missed: Vec::new(),
            sight: String::new(),
            button: Slot::default(),
            only: None,
            manager: Manager::default(),
            ask: None,
            apps: Vec::new(),
            undo: false,
            open: false,
            log: false,
            cleaned: Vec::new(),
            map: MapView::default(),
        }
    }

    pub fn start_scan(&mut self) {
        self.stage = Stage::Scanning;
        self.progress = 0.0;
        self.turn = 0;
        self.sight.clear();
        if self.section.map.take().is_some() {
            self.section.groups.clear();
        }
        if self.section.summary {
            // Kartlar adlarıyla görünür, sonuçları tarama bitince gelir.
            self.section.groups.iter_mut().for_each(|g| g.items.clear());
        }
    }

    /// Aynı sayfada kalarak satırları yeniler; sıralama ve süzgeç baştan hesaplanır.
    pub fn change_groups(&mut self, groups: Vec<Group>) {
        self.section.groups = groups;
        self.manager.shown = None;
    }

    /// Özet sayfası taranırken: sıradaki kart ve bakılan şeyin adı.
    pub fn at_card(&mut self, turn: usize, sight: String) {
        self.turn = turn;
        self.sight = sight;
    }

    /// Tarama bitti; bulunanları sayfaya verir.
    pub fn scan_done(&mut self, groups: Vec<Group>) {
        self.section.groups = groups;
        self.show_results();
    }

    /// Disk haritası taraması bitti.
    pub fn map_done(&mut self, root: super::Node, disk: Option<super::Room>, grown: Option<super::Grown>) {
        self.section.map = Some(root);
        self.map = MapView::default();
        (self.map.disk, self.map.grown) = (disk, grown);
        self.show_results();
    }

    /// Büyüyenlerin listesini açar.
    pub fn show_grown(&mut self) {
        self.map.listing = true;
    }

    /// Haritada açık olan klasöre giden numaralar.
    pub fn map_place(&self) -> &[usize] {
        self.map.place()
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
        self.manager.forget();
        self.only = None;
        let any = match &self.section.map {
            Some(m) => !m.children.is_empty(),
            None => self.section.groups.iter().any(|g| !g.items.is_empty()),
        };
        self.stage = if any { Stage::Results } else { Stage::Empty };
    }

    /// Sol menü yalnızca simgelerden mi oluşsun? Kartlar, yönetici ve temizlik yanındaki yeri kullanır.
    pub fn slim(&self) -> bool {
        match self.stage {
            Stage::Review(_) => true,
            Stage::Intro | Stage::Empty => false,
            Stage::Scanning => self.section.summary,
            Stage::Results => true,
            Stage::Cleaning | Stage::Done => self.section.map.is_none(),
        }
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

    /// Temizlik nerede: her bölümün biten payı ve üzerinde çalışılan bölüm. Halkada her bölümün yeri eşittir.
    pub fn show_work(&mut self, shares: Vec<(usize, f32)>, now: usize) {
        self.progress = shares.iter().map(|s| s.1).sum::<f32>() / shares.len().max(1) as f32;
        self.shares = shares;
        self.turn = now;
    }

    /// `used` içindeki `nth` sıradaki bölümün biten payı.
    pub(super) fn share(&self, used: &[usize], nth: usize) -> f32 {
        if self.shares.is_empty() {
            return (self.progress * used.len() as f32 - nth as f32).clamp(0.0, 1.0);
        }
        self.shares.iter().find(|s| Some(&s.0) == used.get(nth)).map_or(0.0, |s| s.1)
    }

    /// Temizlikte üzerinde çalışılan bölüm.
    pub(super) fn at_work(&self, used: &[usize]) -> Option<usize> {
        let nth = ((self.progress * used.len() as f32) as usize).min(used.len().saturating_sub(1));
        if self.shares.is_empty() {
            used.get(nth).copied()
        } else {
            Some(self.turn).filter(|t| used.contains(t))
        }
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
        self.undo = false;
        self.stage = Stage::Done;
    }

    /// Zemindeki ışık büyük görselin arkasındadır; kartlar açıkken orada görsel yoktur.
    pub fn is_lit(&self) -> bool {
        match self.stage {
            Stage::Results | Stage::Review(_) => false,
            Stage::Scanning | Stage::Cleaning => !self.section.summary,
            Stage::Done => !self.section.summary || self.log,
            _ => true,
        }
    }

    /// Bütün listeleri yan yana açar: bölümün asıl listesinde, o boşsa içinde bir şey olan ilkinde.
    pub fn review_all(&mut self) {
        let full = |g: &Group| !g.items.is_empty();
        let main = Some(self.section.first).filter(|i| self.section.groups.get(*i).is_some_and(full));
        let first = main.or_else(|| self.section.groups.iter().position(full)).unwrap_or(0);
        self.manager.all = true;
        self.stage = Stage::Review(first);
    }

    /// Girişe döner.
    pub fn restart(&mut self) {
        self.stage = Stage::Intro;
        self.progress = 0.0;
        self.only = None;
        self.manager.forget();
        self.cleaned.clear();
        self.map = MapView::default();
    }

    pub(super) fn clean(&mut self, only: Option<usize>) -> Option<Event> {
        self.only = only;
        if self.targets().is_empty() {
            let any = |(i, g): (usize, &Group)| g.opens && if only == Some(i) { g.ready() } else { only.is_none() && g.picked().count() > 0 };
            return self.section.groups.iter().enumerate().any(any).then_some(Event::Open);
        }
        if self.section.confirm.is_some() {
            self.ask = Some(Ask::Clean);
            self.apps.clear();
            return Some(Event::Asked);
        }
        Some(self.begin_clean())
    }

    fn begin_clean(&mut self) -> Event {
        self.progress = 0.0;
        self.shares.clear();
        self.missed.clear();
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
                let mut text = self.section.confirm.clone().unwrap_or_default();
                if !self.section.warning.is_empty() && targets.iter().any(|t| t.1.warns) {
                    text[1].clone_from(&self.section.warning);
                }
                let gone: Vec<u64> = targets.iter().filter(|t| t.1.forever).map(|t| t.1.bytes).collect();
                if let Some([title, all, some]) = self.section.forever.as_ref().filter(|_| !gone.is_empty()) {
                    let part = amount(gone.iter().sum(), gone.len(), &self.section.unit);
                    let note = if gone.len() == targets.len() { all.clone() } else { some.replace("{}", &part) };
                    text = [title.clone(), note];
                }
                // Tek listenin işi, o listenin düğmesinin adını taşır.
                let own = self.only.and_then(|i| self.section.groups.get(i)).map(|g| &g.verb).filter(|v| !v.is_empty());
                (text.map(|t| t.replace("{}", &sum)), own.unwrap_or(&self.section.verb).clone(), w.cancel)
            }
        }
    }

    /// Sayfayı çizer. `area` bütün penceredir; sol menüye yer bırakılır.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<Event> {
        let theme = self.section.theme;
        let mut event = None;
        self.manager.bare.clear();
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
                Stage::Results if self.section.map.is_some() => self.results_map(&mut p, area),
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
            let apps: &[Opener] = if ask == Ask::Clean { &self.apps } else { &[] };
            let answer = dialog(ui, area, st, &theme, [&text[0], &text[1]], [no, &yes], apps);
            if let Some(Answer::Quit(nth)) = answer {
                event = Some(Event::Quit(nth));
            } else if let Some(answer) = answer {
                self.ask = None;
                if answer == Answer::Yes {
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

    /// Temizlik sorusu açık mı?
    pub fn asks(&self) -> bool {
        self.ask == Some(Ask::Clean)
    }

    /// Alttaki büyük yuvarlak düğme.
    pub(super) fn round(&mut self, p: &mut Pen, label: &str, progress: Option<f32>, on: bool) -> bool {
        let st = p.st;
        self.button.draw(p, PAGE[0] / 2.0, label, progress, on, st)
    }

    /// Sol üstteki "Baştan Başla".
    pub(super) fn over_button(&mut self, p: &mut Pen, x: f32) -> Option<Event> {
        if p.plain("bastan", x, 25.0, p.st.words.start_over, Icon::Restart) {
            self.ask = Some(Ask::Reset);
        }
        None
    }

    /// Sonuçların neden eksik olduğu ve gideren düğme; ortası `y`dedir.
    pub(super) fn hint(&self, p: &mut Pen, y: f32) -> Option<Event> {
        let [text, verb] = self.section.hint.as_ref()?;
        let (font, bw) = (p.st.r(15.0), p.button_width(verb, None));
        let wide = p.width(text, font.clone());
        let x = LEFT + (WIDE - 26.0 - wide - 12.0 - bw) / 2.0;
        p.icon(x + 8.0, y, 17.0, Icon::Lock, None);
        p.text(x + 26.0, y, Align2::LEFT_CENTER, text, font, faint(215));
        p.button("ipucu", x + 26.0 + wide + 12.0, y - 15.0, verb, None, Kind::Glass, true).then_some(Event::Hint)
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
        if self.sight.is_empty() {
            p.text(cx, 512.0, Align2::CENTER_CENTER, &self.section.scan_note, p.st.r(16.0), faint(170));
        } else {
            // Yolun sonu daha çok şey söyler, o yüzden baştan kısalır.
            let sight = p.ending(&self.sight, p.st.r(16.0), 760.0);
            p.text(cx, 512.0, Align2::CENTER_CENTER, &sight, p.st.r(16.0), faint(170));
            p.text(cx, 540.0, Align2::CENTER_CENTER, &self.section.scan_note, p.st.r(13.0), faint(110));
        }
        p.ui.ctx().request_repaint();
        if self.round(p, p.st.words.stop, Some(self.progress), true) {
            self.ask = Some(Ask::StopScan);
        }
        None
    }

    // ---- Sonuçlar ----

    /// Bir bulutun sonuçları: solda kimin olduğu, bulunan ve doluluk; sağda alt alta kartlar.
    fn results_beside(&mut self, p: &mut Pen) -> Option<Event> {
        const X: f32 = 178.0;
        const W: f32 = 296.0;
        let s = &self.section;
        p.text(LEFT + WIDE / 2.0, 25.0, Align2::CENTER_CENTER, &s.title, p.st.m(14.5), faint(170));
        p.icon(X + 8.0, 188.0, 17.0, Icon::Cloud, Some(p.theme.accent));
        p.line(X + 25.0, 188.0, 320.0, &s.owner, p.st.r(16.0), faint(200));
        for (i, line) in s.found.lines().enumerate() {
            p.line(X + 2.0, 230.0 + 40.0 * i as f32, 346.0, line, p.st.m(30.0), WHITE);
        }
        let wide = p.width(&s.review_all, p.st.m(14.5)) + 32.0;
        let whole = p.button_in("hepsi", p.rect(X, 321.0, wide, 40.0), &s.review_all, None, Kind::White, true);
        for (i, (icon, room)) in s.stores.iter().enumerate() {
            let y = 422.0 + 60.0 * i as f32;
            p.icon(X + 8.0, y, 17.0, *icon, Some(p.theme.accent));
            let taken = p.text(X + W, y, Align2::RIGHT_CENTER, &room.text, p.st.m(13.0), faint(200)).width();
            p.line(X + 24.0, y, W - taken - 36.0, &room.name, p.st.r(13.0), faint(200));
            p.room(X, y + 20.0, W, room);
        }
        if let Some(event) = self.hint(p, 624.0) {
            return Some(event);
        }
        let shown: Vec<usize> = (0..self.section.groups.len()).filter(|i| !self.section.groups[*i].items.is_empty()).collect();
        const TALL: f32 = 179.0;
        let top = 357.5 - (shown.len() as f32 * (TALL + GAP) - GAP) / 2.0;
        let places = (0..shown.len()).map(|i| Rect::from_min_size(pos2(538.0, top + i as f32 * (TALL + GAP)), vec2(630.0, TALL))).collect();
        let pressed = self.result_cards(p, places, shown);
        self.answer(p, whole, pressed)
    }

    fn results(&mut self, p: &mut Pen) -> Option<Event> {
        if !self.section.stores.is_empty() {
            return self.results_beside(p);
        }
        let cx = LEFT + WIDE / 2.0;
        let (mut bytes, mut count, mut picked, mut picked_bytes) = (0, 0, 0, 0);
        for g in &self.section.groups {
            (bytes, count) = (bytes + g.bytes(), count + g.items.len());
            (picked, picked_bytes) = (picked + g.picked().count(), picked_bytes + g.picked_bytes());
        }
        let unit = &self.section.unit;
        p.text(cx, 25.0, Align2::CENTER_CENTER, &self.section.title, p.st.m(14.5), faint(170));
        // Bulunanın hepsi büyük yazar. Seçili gelen bundan azsa altında ayrıca söylenir.
        let part = picked > 0 && picked < count && !self.section.ready.is_empty();
        let shown: Vec<usize> = (0..self.section.groups.len()).filter(|i| !self.section.groups[*i].items.is_empty()).collect();
        // Bir iki kart alttaki sırayı doldurur; üstte bölümün görseli durur.
        let few = shown.len() <= 2;
        let drop = if few { 200.0 } else { 0.0 };
        if few {
            p.hero(cx, 176.0, 190.0, true);
        }
        // Üç sıra kart varken yazılar yukarı toplanır.
        let dense = shown.len() > 5;
        let title = self.section.found.replace("{}", &amount(bytes, count, unit));
        let two = title.contains('\n');
        let [y, under, all, hint] = heights(dense, two, part);
        let y = drop + y;
        for (i, line) in title.lines().enumerate() {
            p.text(cx, y + PITCH * i as f32, Align2::CENTER_CENTER, line, p.st.b(24.0), WHITE);
        }
        if part {
            let text = self.section.ready.replace("{}", &amount(picked_bytes, picked, unit));
            p.text(cx, drop + under, Align2::CENTER_CENTER, &text, p.st.r(16.0), faint(180));
        }
        let whole = p.large("hepsi", cx, drop + all, &self.section.review_all);
        if let Some(event) = self.hint(p, drop + hint) {
            return Some(event);
        }
        let pressed = self.result_cards(p, bento(shown.len()), shown);
        self.answer(p, whole, pressed)
    }

    /// Sonuç kartları. Basılanın sırasını döndürür: hemen yapılacak olan ve açılacak olan.
    fn result_cards(&mut self, p: &mut Pen, places: Vec<Rect>, shown: Vec<usize>) -> [Option<usize>; 2] {
        let [mut direct, mut open] = [None, None];
        for (r, i) in places.into_iter().zip(shown) {
            let g = &self.section.groups[i];
            result_art(p, r, g, &self.section.unit, &mut self.manager.bare);
            let mut right = r.right() - 20.0;
            let mut place = |p: &Pen, label: &str| {
                let w = p.button_width(label, None) + 6.0;
                right -= w + 8.0;
                p.rect(right + 8.0, r.bottom() - EDGE - TALL_BUTTON, w, TALL_BUTTON)
            };
            // Seçili bir şey yoksa önce bakılsın: yalnızca "İncele" kalır.
            if !g.verb.is_empty() && g.ready() {
                let at = place(p, &g.verb);
                if p.button_in(("dogrudan", i), at, &g.verb, None, Kind::White, true) {
                    direct = Some(i);
                }
            }
            let at = place(p, p.st.words.review);
            if p.button_in(("ac", i), at, p.st.words.review, None, Kind::Glass, true) {
                open = Some(i);
            }
        }
        [direct, open]
    }

    fn answer(&mut self, p: &mut Pen, whole: bool, [direct, open]: [Option<usize>; 2]) -> Option<Event> {
        if let Some(i) = direct {
            return self.clean(Some(i));
        }
        if let Some(i) = open {
            self.stage = Stage::Review(i);
        } else if whole {
            self.review_all();
        }
        self.over_button(p, LEFT)
    }

    fn results_map(&mut self, p: &mut Pen, area: Rect) -> Option<Event> {
        let Some(root) = &mut self.section.map else { return None };
        p.text(LEFT + WIDE / 2.0, 25.0, Align2::CENTER_CENTER, &self.section.title, p.st.m(14.5), faint(170));
        let act = self.map.show(p, root, area);
        self.manager.bare.clone_from(&self.map.bare);
        match act {
            Some(Act::Reveal(tag)) => return Some(Event::Reveal(tag)),
            Some(Act::Review) => {
                let mut items = Vec::new();
                root.marked(&mut Vec::new(), &mut |way| {
                    let [.., parent, n] = way else { return };
                    let mut item = Item::new(&*n.name, &*parent.name, n.size());
                    item.warns = n.warns;
                    item.tag = n.tag;
                    item.tip = way.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(" › ");
                    items.push(item);
                });
                items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
                self.section.groups = vec![Group::new(Icon::Folder, p.st.words.selected, "", "", items)];
                self.stage = Stage::Review(0);
            }
            None => {}
        }
        self.over_button(p, LEFT)
    }

    /// İncelemede bırakılanlar haritada da bırakılır.
    pub(super) fn back_to_map(&mut self) {
        if let Some(root) = &mut self.section.map {
            root.unmark(&self.section.groups.iter().flat_map(|g| &g.items).filter(|i| !i.picked).map(|i| i.tag).collect());
            self.section.groups.clear();
            self.map.forget_marks();
        }
    }

    // ---- Temizlik ----

    fn cleaning(&mut self, p: &mut Pen) -> Option<Event> {
        let shift = self.shift();
        p.o.x -= shift;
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
        let used: Vec<usize> = sums.iter().map(|s| s.0).collect();
        let top = 342.0 - (60.0 + n * 52.0) / 2.0;
        p.wrapped(727.0, top - 24.0, 440.0, 2, 38.0, &self.section.clean_title, p.st.l(32.0), WHITE);
        for (k, (g, b, c)) in sums.iter().enumerate() {
            let g = &self.section.groups[*g];
            let y = top + 74.0 + k as f32 * 52.0;
            let v = self.share(&used, k);
            let on = v > 0.0 || self.at_work(&used) == used.get(k).copied();
            p.badge(742.0, y, 28.0, &g.theme.unwrap_or(p.theme), g.icon);
            p.line(772.0, y, 190.0, &g.name, p.st.m(16.0), if on { WHITE } else { faint(150) });
            p.text(1100.0, y, Align2::RIGHT_CENTER, &amount(*b, *c, g.unit_or(&self.section.unit)), p.st.r(15.0), faint(if on { 200 } else { 120 }));
            if v >= 1.0 {
                tick(p, 1128.0, y);
            } else {
                p.ring(1128.0, y, Some(v));
            }
        }
        p.o.x += shift;
        if self.round(p, p.st.words.stop, Some(self.progress), true) {
            self.ask = Some(Ask::StopClean);
        }
        None
    }

    /// Menü daralınca açılan yerin ortası için temizlik sayfalarının sola kayması.
    fn shift(&self) -> f32 {
        if self.slim() {
            60.0
        } else {
            0.0
        }
    }

    // ---- Bitiş ----

    fn done(&mut self, p: &mut Pen) -> Option<Event> {
        let w = p.st.words.clone();
        let shift = self.shift();
        p.o.x -= shift;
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
        bx += p.button_width(label, None) + 10.0;
        let back = self.undo && p.button("geri-al", bx, top + 118.0, w.put_back, None, Kind::Glass, true);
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
        p.o.x += shift;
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
        back.then_some(Event::PutBack)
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
    pub(super) fn unit_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.unit.is_empty() {
            fallback
        } else {
            &self.unit
        }
    }
}

/// Sonuç kartının düğmelerinin boyu ve kartın kenarına uzaklığı.
const TALL_BUTTON: f32 = 32.0;
const EDGE: f32 = 20.0;

/// Başlığın iki satırının arası.
const PITCH: f32 = 33.0;

/// Kartların üstündeki yazıların yeri: başlığın ilk satırı, altındaki not, büyük düğme ve ipucu. `dense`: üç sıra
/// kart var, `two`: başlık iki satır, `part`: altında not var.
fn heights(dense: bool, two: bool, part: bool) -> [f32; 4] {
    match (dense, two, part) {
        (true, true, true) => [54.0, 114.0, 150.0, 196.0],
        (true, true, false) => [66.0, 0.0, 150.0, 196.0],
        (true, false, true) => [78.0, 106.0, 144.0, 192.0],
        (true, false, false) => [90.0, 0.0, 144.0, 192.0],
        (false, true, true) => [88.0, 150.0, 194.0, 240.0],
        (false, true, false) => [105.0, 0.0, 194.0, 240.0],
        (false, false, true) => [108.0, 140.0, 184.0, 236.0],
        (false, false, false) => [122.0, 0.0, 176.0, 236.0],
    }
}

/// Sonuç kartlarının yerleri: ilki uzundur, ikincisi yer varsa geniştir. Beşe kadar iki, dokuza kadar üç sıra olur;
/// bundan fazlasına yer yoktur.
fn bento(n: usize) -> Vec<Rect> {
    const TOP: f32 = 281.0;
    const TALL: f32 = 408.0;
    const BOTTOM: f32 = TOP + TALL;
    const DENSE_TOP: f32 = 220.0;
    let third = (WIDE - 2.0 * GAP) / 3.0;
    let (two, half) = (third * 2.0 + GAP, (TALL - GAP) / 2.0);
    let (x1, x2, low) = (LEFT + third + GAP, LEFT + 2.0 * (third + GAP), TOP + half + GAP);
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(x, y), vec2(w, h));
    let first = at(LEFT, TOP, third, TALL);
    match n {
        0 => vec![],
        1 => vec![at(LEFT, low, WIDE, half)],
        2 => vec![at(LEFT, low, two, half), at(x2, low, third, half)],
        3 => vec![first, at(x1, TOP, two, half), at(x1, low, two, half)],
        4 => vec![first, at(x1, TOP, two, half), at(x1, low, third, half), at(x2, low, third, half)],
        5 => vec![first, at(x1, TOP, third, half), at(x2, TOP, third, half), at(x1, low, third, half), at(x2, low, third, half)],
        _ => {
            let line = (BOTTOM - DENSE_TOP - 2.0 * GAP) / 3.0;
            // Sütun, sıra, kaç sütun, kaç sıra.
            let cell = |(x, y, w, h): (u8, u8, u8, u8)| {
                let span = |n: u8, one: f32| f32::from(n) * (one + GAP) - GAP;
                at(LEFT + f32::from(x) * (third + GAP), DENSE_TOP + f32::from(y) * (line + GAP), span(w, third), span(h, line))
            };
            let cells: &[_] = match n {
                6 => &[(0, 0, 1, 3), (1, 0, 2, 1), (1, 1, 1, 1), (2, 1, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
                7 => &[(0, 0, 1, 2), (1, 0, 2, 1), (1, 1, 1, 1), (2, 1, 1, 1), (0, 2, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
                8 => &[(0, 0, 1, 2), (1, 0, 1, 1), (2, 0, 1, 1), (1, 1, 1, 1), (2, 1, 1, 1), (0, 2, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
                _ => &[(0, 0, 1, 1), (1, 0, 1, 1), (2, 0, 1, 1), (0, 1, 1, 1), (1, 1, 1, 1), (2, 1, 1, 1), (0, 2, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
            };
            cells.iter().copied().map(cell).collect()
        }
    }
}

/// Karttaki tek simge.
enum Mark {
    Own(egui::load::SizedTexture),
    Drawn(Icon, Option<Icon>),
}

impl Mark {
    fn draw(&self, p: &Pen, x: f32, y: f32, size: f32, theme: &Theme) {
        match self {
            // macOS'un simgelerinin çevresinde boşluk vardır.
            Self::Own(image) => p.image(x, y, size * 1.2, *image),
            Self::Drawn(icon, emblem) => p.object(x, y, size, theme, *icon, *emblem),
        }
    }
}

/// Kartın en çok üç simgesi, en çok yer kaplayan önde: satırların kendi simgeleri ya da türlerininki. Aynı simge bir kez
/// durur. Simgesi daha gelmemiş satırların numaraları `bare` içine eklenir.
fn marks(g: &Group, bare: &mut Vec<usize>) -> Vec<Mark> {
    if g.faces {
        let mut items: Vec<&Item> = g.items.iter().filter(|i| !i.no_file).collect();
        // Başlığı olmayan ilk süzgeç kartın sözünü ettiklerini ayırır: pek kullanılmayan uygulamalar.
        let told = g.filters.first().is_some_and(|f| f[0].is_empty());
        items.sort_by_key(|i| (told && i.fits & 1 == 0, std::cmp::Reverse(i.bytes)));
        let (mut own, mut waiting): (Vec<egui::load::SizedTexture>, usize) = Default::default();
        for item in items {
            if own.len() + waiting == 3 {
                break;
            }
            match item.image {
                Some(image) if own.iter().any(|o| o.id == image.id) => {}
                Some(image) => own.push(image),
                None => {
                    waiting += 1;
                    bare.push(item.tag);
                }
            }
        }
        if !own.is_empty() {
            return own.into_iter().map(Mark::Own).collect();
        }
    }
    // Satırların kendi çizimi varsa önce önerilenlerinki durur: bakım görevleri.
    let mut own: Vec<Icon> = Vec::new();
    for item in g.items.iter().filter(|i| i.smart).chain(g.items.iter().filter(|i| !i.smart)) {
        own.extend(item.mark.filter(|m| !own.contains(m)));
    }
    if !own.is_empty() {
        return own.into_iter().take(3).map(|icon| Mark::Drawn(icon, None)).collect();
    }
    let kinds: Vec<_> = g.shelves.iter().flat_map(|s| &s.families).collect();
    let mut sums = vec![(0u64, 0usize); kinds.len()];
    for item in &g.items {
        if let Some(sum) = sums.get_mut(item.family) {
            *sum = (sum.0 + item.bytes, sum.1 + 1);
        }
    }
    let mut full: Vec<usize> = (0..kinds.len()).filter(|k| sums[*k].1 > 0).collect();
    full.sort_by_key(|k| std::cmp::Reverse(sums[*k]));
    full.truncate(3);
    if full.is_empty() {
        return vec![Mark::Drawn(g.icon, None)];
    }
    full.into_iter().map(|k| Mark::Drawn(kinds[k].icon, kinds[k].emblem)).collect()
}

/// Sonuç kartının zemini, yazısı ve simgeleri. Uzun kartta simgeler ortada, öbürlerinde sağ üsttedir.
fn result_art(p: &mut Pen, r: Rect, g: &Group, unit: &str, bare: &mut Vec<usize>) {
    let theme = g.theme.unwrap_or(p.theme);
    let (x, y, w) = (r.left(), r.top(), r.width());
    p.panel(p.rect(x, y, w, r.height()), 17.0, 46, 38, 52);
    let (tall, wide) = (r.height() > 300.0, w > 600.0);
    let marks = marks(g, bare);
    let side = match () {
        () if tall => 0.0,
        () if wide => 60.0 * marks.len() as f32,
        () => 62.0,
    };
    let room = w - 44.0 - side;
    let title = g.title(unit);
    // Dar kartta yazı biraz küçülür, bir satır daha alır.
    let (rows, pitch, font) = if w < 300.0 { (3, 27.0, 17.5) } else { (2, 32.0, 20.0) };
    let mut ty = y + 15.0 + p.wrapped(x + 22.0, y + 15.0, room, rows, pitch, &title, p.st.b(font), WHITE);
    if tall || wide {
        ty += 5.0;
        ty += p.wrapped(x + 22.0, ty, room, if tall { 4 } else { 2 }, 20.0, &g.note, p.st.r(16.0), faint(176));
    }
    let full = p.ui.opacity();
    if tall {
        // Yazı ile düğmelerin arasında: en büyüğü ortada, öbür ikisi yanlarında.
        let free = r.bottom() - EDGE - TALL_BUTTON - ty;
        let (cx, cy, k) = (r.center().x, ty + free / 2.0, (free / 104.0).clamp(0.5, 1.0));
        let places = if marks.len() == 2 { [(-40.0, 88.0), (62.0, 50.0), (0.0, 0.0)] } else { [(0.0, 92.0), (-108.0, 48.0), (108.0, 48.0)] };
        for (mark, (dx, size)) in marks.iter().zip(places) {
            mark.draw(p, cx + dx, cy, size * k, &theme);
        }
    } else {
        for (k, mark) in marks.iter().take(if wide { 3 } else { 1 }).enumerate() {
            // Sola doğru solar.
            p.ui.set_opacity(full * [1.0, 0.85, 0.4][k]);
            mark.draw(p, r.right() - 42.0 - 60.0 * k as f32, y + 42.0, 46.0, &theme);
        }
        p.ui.set_opacity(full);
    }
}

/// `n` kartı iki satıra kadar dizer.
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
    use super::super::data::{order, Sort};
    use super::*;

    fn flow() -> Flow {
        let mut s = Section::new(Theme::GREEN, "T", "");
        s.groups = vec![
            Group::new(Icon::Trash, "A", "", "Sil", vec![Item::new("a", "", 10), Item::new("b", "", 20).unpicked()]),
            Group::new(Icon::Mail, "B", "", "Sil", vec![Item::new("c", "", 5)]),
        ];
        Flow::new(s)
    }

    /// Whatever stands above the cards has room of its own.
    #[test]
    fn the_headline_covers_nothing() {
        // Half the height of the headline's letters, of the note, of the button and of the hint.
        const HALF: [f32; 4] = [13.0, 9.0, 20.0, 12.0];
        for [dense, two, part] in (0..8).map(|n| [n & 1 != 0, n & 2 != 0, n & 4 != 0]) {
            let [first, note, all, hint] = heights(dense, two, part);
            let last = first + if two { PITCH } else { 0.0 };
            let mut stack = vec![(25.0, 9.0), (first, HALF[0]), (all, HALF[2]), (hint, HALF[3])];
            if two {
                stack.insert(2, (last, HALF[0]));
            }
            if part {
                stack.insert(stack.len() - 2, (note, HALF[1]));
            }
            assert!(stack.windows(2).all(|w| w[0].0 + w[0].1 <= w[1].0 - w[1].1), "{dense} {two} {part}: {stack:?}");
            let cards = bento(if dense { 9 } else { 5 })[0].top();
            assert!(hint + HALF[3] <= cards, "{dense} {two} {part}");
        }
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
    fn groups_need_not_be_done_in_their_order() {
        let mut f = flow();
        let used = [0, 1, 4];
        // Kimse bir şey söylemediyse sırayla.
        f.progress = 0.5;
        assert_eq!((f.at_work(&used), [0, 1, 2].map(|n| f.share(&used, n))), (Some(1), [1.0, 0.5, 0.0]));
        f.show_work(vec![(0, 1.0), (1, 0.0), (4, 0.5)], 4);
        assert_eq!((f.at_work(&used), [0, 1, 2].map(|n| f.share(&used, n)), f.progress), (Some(4), [1.0, 0.0, 0.5], 0.5));
        f.begin_clean();
        assert_eq!((f.at_work(&used), f.share(&used, 0)), (Some(0), 0.0));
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
        assert_eq!(f.clean(None), Some(Event::Asked));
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
        assert_eq!(f.clean(None), Some(Event::Asked));
        assert_eq!(f.stage, Stage::Results);
        assert_eq!(f.question(Ask::Clean, &Words::default()).0[0], "15 B silinsin mi?");
        // Kalıcı silinecek varsa soru değişir ve ne kadarının geri gelmeyeceğini söyler.
        f.section.forever = Some(["{} temizlensin mi?", "Hepsi kalıcı.", "{} kalıcı."].map(Into::into));
        assert_eq!(f.question(Ask::Clean, &Words::default()).0[0], "15 B silinsin mi?");
        f.section.groups[0].items[0].forever = true;
        assert_eq!(f.question(Ask::Clean, &Words::default()).0, ["15 B temizlensin mi?", "10 B kalıcı."]);
        f.section.groups[1].items[0].picked = false;
        assert_eq!(f.question(Ask::Clean, &Words::default()).0, ["10 B temizlensin mi?", "Hepsi kalıcı."]);
        f.section.groups[1].items[0].picked = true;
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
    fn result_cards_stay_inside_and_apart() {
        for n in 0..=9 {
            let t = bento(n);
            assert_eq!(t.len(), n);
            for (i, a) in t.iter().enumerate() {
                assert!(a.left() >= LEFT - 0.1 && a.right() <= LEFT + WIDE + 0.1 && a.bottom() <= 689.1);
                assert!(t[..i].iter().all(|b| !a.shrink(1.0).intersects(*b)));
            }
        }
    }

    #[test]
    fn a_result_card_shows_its_largest_kinds() {
        let family = |icon| super::super::data::Family::new(icon, "", "");
        let mut g = Group::new(Icon::Trash, "A", "", "", vec![Item::new("a", "", 1), Item::new("b", "", 9), Item::new("c", "", 5)]);
        let icons =
            |g: &Group, bare: &mut Vec<usize>| marks(g, bare).iter().map(|m| if let Mark::Drawn(i, _) = m { *i } else { Icon::Info }).collect::<Vec<_>>();
        assert_eq!(icons(&g, &mut Vec::new()), [Icon::Trash]);
        g.shelves = vec![super::super::data::Shelf::new("", "", [Icon::Clock, Icon::Paper, Icon::Code, Icon::Phone].map(family).into())];
        for (n, item) in g.items.iter_mut().enumerate() {
            (item.family, item.tag) = (n, n + 1);
        }
        assert_eq!(icons(&g, &mut Vec::new()), [Icon::Paper, Icon::Code, Icon::Clock]);
        // Satırların kendi simgeleri istenir; gelene kadar türlerininki durur.
        let mut bare = Vec::new();
        g.faces = true;
        assert_eq!((icons(&g, &mut bare).len(), bare), (3, vec![2, 3, 1]));
        // Aynı uygulamanın iki dosyası tek simge olur, sıradaki satıra yer açılır.
        let image = |n| Some(egui::load::SizedTexture::new(egui::TextureId::User(n), [1.0, 1.0]));
        g.items.push(Item::new("d", "", 0));
        (g.items[1].image, g.items[2].image, g.items[0].image) = (image(7), image(7), image(8));
        let mut bare = Vec::new();
        assert_eq!((icons(&g, &mut bare), bare), (vec![Icon::Info; 2], vec![g.items[3].tag]));
    }

    #[test]
    fn the_light_goes_out_behind_the_cards() {
        let mut f = flow();
        assert!(f.is_lit());
        f.start_scan();
        assert!(f.is_lit());
        let g = f.section.groups.clone();
        f.scan_done(g);
        assert!(!f.is_lit());
        // Özet sayfası bitince de kartlarla durur; kayıt açılınca büyük görsel gelir.
        (f.section.summary, f.stage) = (true, Stage::Done);
        assert!(!f.is_lit());
        f.log = true;
        assert!(f.is_lit());
    }
}
