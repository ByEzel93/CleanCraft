//! Birbirine benzeyen fotoğrafların takımı: küçükleri alt alta, yanlarında seçilenin büyüğü ve bilgileri.

use super::data::Group;
use super::flow::Event;
use super::kit::Pen;
use super::rows::{context, pale, Look};
use super::sheet::{check, tile, GREY, INK};
use crate::widgets::{color, info};
use crate::Icon;
use egui::load::SizedTexture;
use egui::{pos2, vec2, Align2, Color32, CursorIcon, Key, Rect, ScrollArea, Sense, Stroke, StrokeKind, UiBuilder};

/// Bir fotoğrafın yakından bakılacak kadar büyüğü ve bilgileri.
#[derive(Clone, Debug)]
pub struct Large {
    /// Satırın numarası.
    pub tag: usize,
    /// Yoksa küçüğü gerilir.
    pub picture: Option<SizedTexture>,
    /// Ad ve değer.
    pub facts: Vec<[String; 2]>,
}

/// Küçüklerin boyu ve aralığı.
const SIDE: f32 = 50.0;
const PITCH: f32 = 61.5;
/// Büyüğün, küçüklerin solundan uzaklığı.
const BESIDE: f32 = 94.0;

/// `order` takımın satırlarıdır; `shown` büyüğü duranın sırasıdır ve basılınca değişir.
pub(super) fn gallery(
    p: &mut Pen,
    list: Rect,
    g: &mut Group,
    order: &[usize],
    shown: &mut Option<usize>,
    large: Option<&Large>,
    look: &Look,
    asked: &mut Option<Event>,
) {
    let Some(first) = order.first() else { return };
    let mut at = shown.filter(|s| order.contains(s)).unwrap_or(*first);
    let free = !look.busy && p.ui.ctx().memory(|m| m.focused().is_none());
    let pressed = |p: &Pen, key: Key| free && p.ui.input(|i| i.key_pressed(key));
    let step = i32::from(pressed(p, Key::ArrowDown)) - i32::from(pressed(p, Key::ArrowUp));
    let place = order.iter().position(|i| *i == at).unwrap_or(0) as i32 + step;
    if let Some(next) = usize::try_from(place).ok().and_then(|n| order.get(n)) {
        at = *next;
    }

    let (o, st, theme, tones) = (p.o, p.st, p.theme, &look.tones);
    let ink = color(tones.ink);
    let mut hit = None;
    p.ui.scope_builder(UiBuilder::new().max_rect(list.with_max_x(list.left() + BESIDE - 6.0)).id_salt("kucukler"), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().id_salt(("kucukler", *first)).auto_shrink(false).show(ui, |ui| {
            ui.add_space(6.0);
            for i in order {
                let it = &mut g.items[*i];
                let (rect, resp) = ui.allocate_exact_size(vec2(BESIDE - 6.0, PITCH), Sense::click());
                info(&resp, true, &it.name);
                let mut p = Pen::new(ui, o, st, theme);
                let (x, y) = (rect.left() - o.x + 47.0, rect.center().y - o.y);
                let frame = Rect::from_center_size(rect.left_center() + vec2(47.0, 0.0), vec2(SIDE, SIDE));
                match (it.picture, it.image) {
                    (Some(picture), _) | (None, Some(picture)) => p.photo(x, y, SIDE, picture),
                    _ => p.object(x, y, 40.0, &look.skin, look.icon.0, look.icon.1),
                }
                if *i == at {
                    p.ui.painter().rect_stroke(frame.expand(3.5), 10.0, Stroke::new(2.0_f32, ink), StrokeKind::Middle);
                    if step != 0 {
                        resp.scroll_to_me(None);
                    }
                }
                if it.locked {
                    // Kalan: yeşil nokta.
                    let dot = frame.right_top() + vec2(-3.0, 3.0);
                    p.ui.painter().circle_filled(dot, 7.0, Color32::WHITE);
                    p.ui.painter().circle_filled(dot, 5.5, Color32::from_rgb(82, 200, 74));
                } else {
                    let corner = frame.left_top() + vec2(13.0, 13.0);
                    p.ui.painter().rect_filled(Rect::from_center_size(corner, vec2(17.0, 17.0)), 4.5, Color32::from_white_alpha(225));
                    if check(&mut p, ("foto", *i), x - SIDE / 2.0 + 13.0, y - SIDE / 2.0 + 13.0, it.picked, &it.name, true, tones) {
                        it.picked = !it.picked;
                    }
                }
                if resp.clicked() {
                    hit = Some(*i);
                }
                egui::Popup::context_menu(&resp).style(move |s: &mut egui::Style| pale(s, ink)).show(|ui| context(ui, st, it, asked));
                resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&it.name);
            }
        });
    });
    at = hit.unwrap_or(at);
    *shown = Some(at);

    let it = &g.items[at];
    let large = large.filter(|l| l.tag == it.tag);
    let (left, right) = (list.left() + BESIDE, list.right() - 28.0);
    let name = list.bottom() - 149.0;
    let frame = Rect::from_min_max(pos2(left, list.top() + 10.0), pos2(right, name - 32.0));
    if let Some(picture) = large.and_then(|l| l.picture).or(it.picture) {
        let size = picture.size * (frame.size() / picture.size).min_elem();
        let r = Rect::from_min_size(pos2(frame.left(), frame.center().y - size.y / 2.0), size);
        egui::Image::from_texture(picture).corner_radius(4.0).paint_at(p.ui, r);
    }

    let (x, y, mut room) = (left - o.x + 2.0, name - o.y, right - left);
    if let Some((choice, _)) = it.choices.first().filter(|_| !it.locked) {
        let r = Rect::from_min_size(pos2(right - p.width(choice, st.m(14.0)), name - 12.0), vec2(p.width(choice, st.m(14.0)), 24.0));
        let resp = p.ui.interact(r, p.ui.id().with("bu-kalsin"), if look.busy { Sense::hover() } else { Sense::click() });
        info(&resp, !look.busy, choice);
        p.text(right - o.x, y, Align2::RIGHT_CENTER, choice, st.m(14.0), ink);
        room -= r.width() + 16.0;
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *asked = Some(Event::Choose(it.tag, 0));
        }
    }
    p.line(x, y, room, &it.name, st.b(15.5), INK);
    let room = right - left - 30.0;
    p.line(x, y + 23.0, room, &it.detail, st.r(13.5), GREY);
    if !it.no_file {
        let end = x + p.width(&it.detail, st.r(13.5)).min(room);
        if tile(p, "goster-buyuk", end + 17.0, y + 23.0, Icon::Folder, st.words.reveal, !look.busy, tones) {
            *asked = Some(Event::Reveal(it.tag));
        }
        if pressed(p, Key::Space) {
            *asked = Some(Event::Look(it.tag));
        }
    }
    let facts = large.map_or(&[][..], |l| &l.facts);
    let wide = facts.iter().map(|f| p.width(&f[0], st.m(13.5))).fold(70.0, f32::max) + 24.0;
    for (n, [label, value]) in facts.iter().enumerate() {
        let y = y + 51.0 + 24.5 * n as f32;
        p.text(x, y, Align2::LEFT_CENTER, &format!("{label}:"), st.m(13.5), GREY);
        p.line(x + wide, y, right - o.x - x - wide, value, st.m(13.5), INK);
    }
}
