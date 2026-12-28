//! Yöneticinin satırları: onay kutusu, simge, ad; sağda tarih, boyut ve içini açan ok.

use super::data::{size_text, Group, Item};
use super::flow::Event;
use super::kit::{Pen, WHITE};
use super::sheet::{arrow, check, tile, Tones, GREY, INK, RULE};
use crate::widgets::color;
use crate::{Icon, Theme};
use egui::{vec2, Align2, Color32, Rect, ScrollArea, Sense, Ui, UiBuilder};

/// Satırların ortak görünümü.
pub(super) struct Look {
    pub icon: (Icon, Option<Icon>),
    pub skin: Theme,
    /// Açık listenin altındaki satırlara basılmaz.
    pub busy: bool,
    /// Ayrıntısı yanda duran satır. Varsa satıra basmak işaretlemez, ayrıntısını açar.
    pub chosen: Option<usize>,
    pub tones: Tones,
}

/// Satırların sağındaki sütunlar, sağ kenardan sola.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Columns {
    /// Tarihin ve boyutun sol kenarı.
    aside: Option<f32>,
    size: Option<f32>,
    /// Oku olan satırların okunun ortası.
    arrow: Option<f32>,
    /// Küçük düğmenin ortası.
    tile: f32,
}

impl Columns {
    fn of(g: &Group, end: f32) -> Self {
        let any = |f: fn(&Item) -> bool| g.items.iter().any(f);
        let arrow = any(|it| it.inside.is_some()).then_some(end - 20.0);
        let free = if arrow.is_some() { end - 50.0 } else { end };
        let size = any(|it| it.bytes > 0).then_some(free - 71.0);
        let aside = any(|it| !it.aside.is_empty()).then(|| size.map_or(free - 110.0, |x| x - 108.0));
        let first = aside.or(size).or(arrow.map(|x| x - 14.0));
        Self { aside, size, arrow, tile: first.map_or(end - 20.0, |x| x - 32.0) }
    }
}

pub(super) const ROW: f32 = 72.0;
/// Adın solu, satırın kenarından.
const NAME: f32 = 111.0;

/// Satırları çizer. Ayrıntısı yanda duran listede, basılan satırın numarasını döndürür.
pub(super) fn rows(
    p: &mut Pen,
    list: Rect,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    g: &mut Group,
    order: &[usize],
    look: &Look,
    bare: &mut Vec<usize>,
    asked: &mut Option<Event>,
) -> Option<usize> {
    let (o, st, theme, tones) = (p.o, p.st, p.theme, &look.tones);
    let wide = list.width() - 10.0;
    let columns = Columns::of(g, list.left() - o.x + wide);
    let mut hit = None;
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
                let x = edge + f32::from(it.depth) * 30.0;
                let over = resp.contains_pointer();
                let back = rect.shrink2(vec2(0.0, 4.0));
                if look.chosen == Some(*i) {
                    p.ui.painter().rect_filled(back, 9.0, tones.family);
                } else if over {
                    p.ui.painter().rect_filled(back, 9.0, tones.hover);
                }
                if it.depth > 0 {
                    // Açılan klasörün içindekiler bir çizginin arkasında durur.
                    p.ui.painter().rect_filled(p.rect(x - 1.0, mid - ROW / 2.0, 2.0, ROW), 0.0, RULE);
                }
                let shows = !it.tip.is_empty();
                if it.locked && below.is_empty() && shows {
                    // Seçilemeyen satırda kutunun yerinde nedeni durur.
                    tile(&mut p, ("neden", salt, *i), x + 28.0, mid, Icon::Info, &it.tip, false, tones);
                } else {
                    let free = !it.locked || !below.is_empty();
                    let marked = check(&mut p, ("satir", salt, *i), x + 28.0, mid, it.picked || whole, &it.name, free, tones);
                    if marked || (resp.clicked() && look.chosen.is_none()) {
                        turn = !below.is_empty();
                        it.picked ^= !it.locked;
                    }
                }
                if resp.clicked() {
                    hit = Some(*i);
                }
                match (it.picture, it.image) {
                    (Some(picture), _) => p.photo(x + 76.0, mid, 44.0, picture),
                    (None, Some(image)) => p.image(x + 76.0, mid, 42.0, image),
                    (None, None) => {
                        if !it.no_file {
                            bare.push(it.tag);
                        }
                        let (icon, emblem) = it.mark.map_or(look.icon, |m| (m, None));
                        p.object(x + 76.0, mid, 36.0, &look.skin, icon, emblem);
                    }
                }
                right_side(&mut p, (salt, *i), it, columns, mid, over, look, asked);
                let room = columns.tile - 22.0 - (x + NAME);
                if it.detail.is_empty() {
                    p.line(x + NAME, mid, room, &it.name, st.m(15.0), INK);
                } else {
                    p.line(x + NAME, mid - 10.5, room, &it.name, st.m(15.0), INK);
                    p.line(x + NAME, mid + 11.5, room, &it.detail, st.r(13.0), GREY);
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
    hit
}

/// Tarih, boyut ve ok. Dosyası olan satırı klasöründe gösteren düğme yalnızca satırın üstündeyken görünür; dosyası
/// olmayanın açıklaması hep durur.
fn right_side(
    p: &mut Pen,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    it: &Item,
    columns: Columns,
    mid: f32,
    over: bool,
    look: &Look,
    asked: &mut Option<Event>,
) {
    let (st, tones) = (p.st, &look.tones);
    if let Some(x) = columns.aside {
        p.line(x, mid, columns.size.map_or(108.0, |size| size - x - 6.0), &it.aside, st.m(14.0), GREY);
    }
    if let Some(x) = columns.size.filter(|_| it.bytes > 0) {
        p.text(x, mid, Align2::LEFT_CENTER, &size_text(it.bytes), st.m(14.0), GREY);
    }
    if let (Some(x), Some(open)) = (columns.arrow, it.inside) {
        if arrow(p, ("ok", salt), x, mid, open, st.words.inside, !look.busy, tones) {
            *asked = Some(Event::Inside(it.tag));
        }
    }
    if it.tip.is_empty() {
        return;
    }
    if it.no_file {
        if !it.locked {
            tile(p, ("bilgi", salt), columns.tile, mid, Icon::Info, &it.tip, false, tones);
        }
    } else if over && tile(p, ("goster", salt), columns.tile, mid, Icon::Folder, st.words.reveal, !look.busy, tones) {
        *asked = Some(Event::Reveal(it.tag));
    }
}

/// Beyaz sayfanın üstünde açılan menünün görünüşü; üstüne gelinen satır `ink` renginde dolar.
pub(super) fn pale(style: &mut egui::Style, ink: Color32) {
    style.visuals = egui::Visuals::light();
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = vec2(8.0, 5.0);
    for w in [&mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active] {
        (w.weak_bg_fill, w.bg_fill, w.expansion) = (ink, ink, 0.0);
        w.fg_stroke.color = WHITE;
    }
}

/// Satırın sağ tık menüsü.
pub(super) fn context(ui: &mut Ui, st: &super::Style, it: &mut Item, asked: &mut Option<Event>) {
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
    fn columns_only_take_room_that_is_used() {
        let group = |items: Vec<Item>| Group::new(Icon::Folder, "", "", "", items);
        let plain = Columns::of(&group(vec![Item::new("a", "", 0)]), 800.0);
        assert_eq!(plain, Columns { aside: None, size: None, arrow: None, tile: 780.0 });
        let mut item = Item::new("a", "", 5);
        assert_eq!(Columns::of(&group(vec![item.clone()]), 800.0).size, Some(729.0));
        item.aside = "2 May".into();
        item.inside = Some(false);
        let full = Columns::of(&group(vec![item]), 800.0);
        assert_eq!((full.aside, full.size, full.arrow), (Some(571.0), Some(679.0), Some(780.0)));
        assert!(full.tile < 571.0);
    }
}
