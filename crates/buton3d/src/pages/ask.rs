//! Uyarı ve onay penceresi. Temizlemeden önce açık uygulamaları da gösterir; hepsi kapanınca küçülür.

use super::kit::{faint, mixed, panel, Kind, Pen, Style, WHITE};
use crate::{Icon, Theme};
use egui::{vec2, Align2, Rect, ScrollArea, Sense, Ui, UiBuilder};

/// Kapanması iyi olan açık uygulama.
#[derive(Clone, Debug, PartialEq)]
pub struct Opener {
    pub name: String,
    pub image: Option<egui::load::SizedTexture>,
    pub state: Quitting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quitting {
    #[default]
    Open,
    /// Kapanması istendi.
    Asked,
    /// İstendi ama açık kaldı; belki bir şey soruyordur.
    Stays,
}

/// Pencerede ne yapıldığı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// Bu sıradaki uygulama kapansın; `None` hepsi.
    Quit(Option<usize>),
}

const WIDTH: f32 = 440.0;
const LINE: f32 = 44.0;
/// Listede kaydırmadan görünen uygulama sayısı.
const SEEN: usize = 4;

/// İki düğmeli uyarı penceresi. `apps` boş değilse altında açık uygulamalar durur.
#[allow(clippy::too_many_arguments)]
pub fn dialog(ui: &mut Ui, area: Rect, st: &Style, theme: &Theme, text: [&str; 2], buttons: [&str; 2], apps: &[Opener]) -> Option<Answer> {
    let mut p = Pen::new(ui, area.min, st, *theme);
    let away = p.veil(area, "uyari");
    let list = apps.len().min(SEEN) as f32 * LINE;
    let more = if apps.is_empty() { 0.0 } else { list + 72.0 };
    let (w, h) = (WIDTH, 172.0 + more);
    let (x, y) = ((area.width() - w) / 2.0, (area.height() - h) / 2.0);
    let r = p.rect(x, y, w, h);
    panel(p.ui, r, 18.0, mixed(theme, 0.62, 1.0), mixed(theme, 0.36, 1.0), 80);
    p.wrapped(x + 24.0, y + 22.0, w - 48.0, 2, 23.0, text[0], st.b(17.0), WHITE);
    p.wrapped(x + 24.0, y + 74.0, w - 48.0, 2, 20.0, text[1], st.r(14.0), faint(180));
    let mut answer = None;
    if !apps.is_empty() {
        p.wrapped(x + 24.0, y + 128.0, w - 48.0, 2, 19.0, st.words.apps_open, st.m(14.0), WHITE);
        let place = p.rect(x + 16.0, y + 174.0, w - 32.0, list);
        answer = rows(&mut p, place, apps);
        if apps.len() > 1 && p.button("hepsi", x + 24.0, y + h - 50.0, st.words.quit_all, None, Kind::Glass, apps.iter().any(|a| a.state != Quitting::Asked)) {
            answer = Some(Answer::Quit(None));
        }
    }
    let w1 = p.button_width(buttons[1], None);
    let w0 = p.button_width(buttons[0], None);
    let yes = p.button("evet", x + w - 24.0 - w1, y + h - 50.0, buttons[1], None, Kind::White, true);
    let no = p.button("hayir", x + w - 36.0 - w1 - w0, y + h - 50.0, buttons[0], None, Kind::Glass, true);
    let esc = p.ui.input(|i| i.key_pressed(egui::Key::Escape));
    if yes {
        Some(Answer::Yes)
    } else if no || away || esc {
        Some(Answer::No)
    } else {
        answer
    }
}

fn rows(p: &mut Pen, r: Rect, apps: &[Opener]) -> Option<Answer> {
    let (o, st, theme) = (p.o, p.st, p.theme);
    let mut hit = None;
    p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt("acik-uygulamalar"), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().id_salt("acik-uygulamalar").auto_shrink(false).show(ui, |ui| {
            for (i, app) in apps.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(r.width(), LINE), Sense::hover());
                let p = &mut Pen::new(ui, o, st, theme);
                let (x, mid) = (rect.left() - o.x, rect.center().y - o.y);
                p.panel(rect.shrink2(vec2(0.0, 2.0)), 10.0, 16, 12, 0);
                match app.image {
                    Some(image) => p.image(x + 26.0, mid, 28.0, image),
                    None => p.icon(x + 26.0, mid, 22.0, Icon::Apps, None),
                }
                let label = st.words.quit;
                let bw = p.button_width(label, None);
                let right = x + rect.width() - 8.0;
                let state = match app.state {
                    Quitting::Open => "",
                    Quitting::Asked => st.words.quitting,
                    Quitting::Stays => st.words.stays_open,
                };
                let mut end = right;
                if app.state != Quitting::Asked {
                    end -= bw + 10.0;
                    if p.button(("kapat", i), right - bw, mid - 15.0, label, None, Kind::Glass, true) {
                        hit = Some(Answer::Quit(Some(i)));
                    }
                }
                let sw = if state.is_empty() { 0.0 } else { p.width(state, st.r(13.0)) + 10.0 };
                p.text(end, mid, Align2::RIGHT_CENTER, state, st.r(13.0), faint(180));
                p.line(x + 50.0, mid, end - sw - x - 50.0, &app.name, st.m(14.5), WHITE);
            }
        });
    });
    hit
}
