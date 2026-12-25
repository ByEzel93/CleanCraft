//! Ayarlar sayfası: solda bölümler, sağda satırları.

use super::kit::{faint, mixed, panel, Kind, Pen, Style, WHITE};
use super::PAGE;
use crate::widgets::info;
use crate::{Icon, Theme};
use egui::{vec2, Align2, Rect, ScrollArea, Sense, Ui, UiBuilder};

/// Bir ayar satırı.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// Altındaki satırların başlığı.
    Head(String),
    /// Kendi başına duran açıklama.
    Note(String),
    Switch {
        name: String,
        note: String,
        on: bool,
    },
    /// Birkaç seçenekten biri.
    Choice {
        name: String,
        options: Vec<String>,
        picked: usize,
    },
    /// Bir öğe ve düğmesi.
    Entry {
        icon: Icon,
        name: String,
        note: String,
        button: String,
    },
}

impl Line {
    pub fn switch(name: impl Into<String>, note: impl Into<String>, on: bool) -> Self {
        Self::Switch { name: name.into(), note: note.into(), on }
    }
    fn height(&self) -> f32 {
        match self {
            Self::Head(_) => 44.0,
            Self::Note(_) => 48.0,
            Self::Switch { note, .. } if note.is_empty() => 40.0,
            Self::Choice { .. } => 50.0,
            Self::Switch { .. } | Self::Entry { .. } => 54.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub icon: Icon,
    pub theme: Theme,
    pub name: String,
    pub lines: Vec<Line>,
}

/// Sayfada olan: geri dönüldü ya da bir satır değişti.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Back,
    /// Bölüm ve satır. Satırın yeni hali `tabs` içindedir.
    Line(usize, usize),
}

pub struct Settings {
    pub theme: Theme,
    pub title: String,
    pub tabs: Vec<Tab>,
    pub at: usize,
}

impl Settings {
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<Change> {
        let extra = ((area.size() - vec2(PAGE[0], PAGE[1])) / 2.0).max(egui::Vec2::ZERO);
        let (o, theme) = (area.min + extra, self.theme);
        let mut p = Pen::new(ui, o, st, theme);
        let r = p.rect(268.0, 64.0, 916.0, 636.0);
        panel(p.ui, r, 20.0, mixed(&theme, 0.55, 0.50), mixed(&theme, 0.25, 0.62), 60);
        let back = p.button("geri", 272.0, 20.0, st.words.back, Some(Icon::Back), Kind::Glass, true);
        p.text(290.0, 98.0, Align2::LEFT_CENTER, &self.title, st.l(26.0), WHITE);
        p.ui.painter().rect_filled(p.rect(268.0, 130.0, 916.0, 1.0), 0.0, faint(26));
        p.ui.painter().rect_filled(p.rect(530.0, 131.0, 1.0, 569.0), 0.0, faint(26));
        self.at = self.at.min(self.tabs.len().saturating_sub(1));
        for (i, tab) in self.tabs.iter().enumerate() {
            let y = 142.0 + i as f32 * 48.0;
            let r = p.rect(278.0, y, 242.0, 46.0);
            let resp = p.ui.interact(r, p.ui.id().with(("ayar-bolumu", i)), Sense::click());
            info(&resp, true, &tab.name);
            if i == self.at {
                p.panel(r, 12.0, 44, 30, 60);
            } else if resp.hovered() {
                p.panel(r, 12.0, 20, 14, 0);
            }
            p.badge(302.0, y + 23.0, 28.0, &tab.theme, tab.icon);
            p.line(326.0, y + 23.0, 186.0, &tab.name, st.m(15.0), WHITE);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.at = i;
            }
        }
        let at = self.at;
        let mut hit = back.then_some(Change::Back);
        let Some(tab) = self.tabs.get_mut(at) else { return hit };
        let list = p.rect(540.0, 138.0, 636.0, 554.0);
        p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt(("ayarlar", at)), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt(("ayar-satirlari", at)).auto_shrink(false).show(ui, |ui| {
                for (i, line) in tab.lines.iter_mut().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(vec2(620.0, line.height()), Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let mut p = Pen::new(ui, o, st, theme);
                    if draw(&mut p, rect.left() - o.x, rect.top() - o.y, i, line) {
                        hit = Some(Change::Line(at, i));
                    }
                }
            });
        });
        hit
    }
}

/// Satırı çizer; değiştiyse ya da düğmesine basıldıysa `true`.
fn draw(p: &mut Pen, x: f32, y: f32, i: usize, line: &mut Line) -> bool {
    let st = p.st;
    match line {
        Line::Head(text) => {
            p.line(x + 16.0, y + 28.0, 590.0, text, st.b(15.0), WHITE);
            false
        }
        Line::Note(text) => {
            p.wrapped(x + 16.0, y + 4.0, 590.0, 2, 19.0, text, st.r(13.5), faint(165));
            false
        }
        Line::Switch { name, note, on } => {
            let r = p.rect(x, y, 612.0, if note.is_empty() { 40.0 } else { 54.0 });
            let resp = p.ui.interact(r, p.ui.id().with(("ayar-satiri", i)), Sense::click());
            if resp.hovered() {
                p.panel(r, 10.0, 20, 14, 0);
            }
            let middle = if note.is_empty() { y + 20.0 } else { y + 18.0 };
            p.line(x + 46.0, middle, 556.0, name, st.m(14.5), WHITE);
            if !note.is_empty() {
                p.line(x + 46.0, y + 37.0, 556.0, note, st.r(13.0), faint(160));
                resp.clone().on_hover_text(note.as_str());
            }
            let hit = p.check(("ayar", i), x + 24.0, middle + 2.0, *on as u8 as f32, name, true) || resp.clicked();
            *on ^= hit;
            hit
        }
        Line::Choice { name, options, picked } => {
            p.line(x + 16.0, y + 25.0, 240.0, name, st.m(14.5), WHITE);
            let widths: Vec<f32> = options.iter().map(|o| p.button_width(o, None)).collect();
            let mut bx = x + 608.0 - widths.iter().sum::<f32>() - 6.0 * options.len().saturating_sub(1) as f32;
            let mut hit = false;
            for (k, (option, w)) in options.iter().zip(&widths).enumerate() {
                let kind = if k == *picked { Kind::Accent } else { Kind::Glass };
                if p.button(("ayar-secenek", i, k), bx, y + 10.0, option, None, kind, true) && k != *picked {
                    *picked = k;
                    hit = true;
                }
                bx += w + 6.0;
            }
            hit
        }
        Line::Entry { icon, name, note, button } => {
            p.icon(x + 28.0, y + 27.0, 22.0, *icon, None);
            let bw = if button.is_empty() { 0.0 } else { p.button_width(button, None) };
            let w = 552.0 - bw;
            if note.is_empty() {
                p.line(x + 50.0, y + 27.0, w, name, st.m(14.5), WHITE);
            } else {
                p.line(x + 50.0, y + 18.0, w, name, st.m(14.5), WHITE);
                p.line(x + 50.0, y + 37.0, w, note, st.r(13.0), faint(160));
            }
            p.ui.painter().rect_filled(p.rect(x + 10.0, y + 53.0, 592.0, 1.0), 0.0, faint(12));
            !button.is_empty() && p.button(("ayar-dugme", i), x + 608.0 - bw, y + 12.0, button, None, Kind::Glass, true)
        }
    }
}
