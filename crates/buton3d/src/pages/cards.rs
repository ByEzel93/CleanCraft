//! Bütün bölümleri tek sayfada özetleyen kartlar (Akıllı Bakım). Tararken ve çalışırken sıradaki kart büyür,
//! ötekiler ona yer açar.

use super::data::{amount, Group};
use super::flow::{Ask, Event, Flow, Stage, CORNER, GAP, LEFT, WIDE};
use super::kit::{between, faint, panel, Kind, Pen, Words, WHITE};
use crate::theme::mix;
use crate::widgets::glide;
use crate::Theme;
use egui::{pos2, vec2, Align2, Color32, Rect, Vec2};

/// Kartların yer değiştirme süresi, saniye.
const SLIDE: f32 = 0.55;
/// Büyüyen kartın eni; o satırda kalan yer ötekilere bölünür.
const FOCUS: f32 = 600.0;
const TALL: f32 = 393.0;
const LOW: f32 = 169.0;

/// Kartın o anki hâli.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Waiting,
    /// Sıra onda.
    Now,
    Over,
}

/// Kartın yazıları.
struct Say {
    big: String,
    small: String,
    /// Büyükken ortada duran başlık ve altındaki satır.
    busy: [String; 2],
    quiet: bool,
    /// Sağ altta düğme durur; yazı ona yer bırakır.
    button: bool,
}

impl Flow {
    pub(super) fn cards(&mut self, p: &mut Pen) -> Option<Event> {
        let (stage, w) = (self.stage, p.st.words.clone());
        let cx = LEFT + WIDE / 2.0;
        let n = self.section.groups.len();
        p.text(cx, 25.0, Align2::CENTER_CENTER, &self.section.title, p.st.m(14.5), faint(170));
        let used: Vec<usize> = (0..n).filter(|i| self.section.groups[*i].on && self.section.groups[*i].picked().count() > 0).collect();
        let focus = match stage {
            Stage::Scanning => n.checked_sub(1).map(|last| self.turn.min(last)),
            Stage::Cleaning => self.at_work(&used),
            _ => None,
        };
        let headline = match stage {
            Stage::Results => &self.section.found,
            Stage::Done => &self.section.done_title,
            _ => "",
        };
        if !headline.is_empty() {
            let size = 31.0 * (1000.0 / p.width(headline, p.st.r(31.0))).min(1.0);
            let hinted = stage == Stage::Results && self.section.hint.is_some();
            p.text(cx, if hinted { 91.0 } else { 110.0 }, Align2::CENTER_CENTER, headline, p.st.r(size), WHITE);
            if let Some(event) = hinted.then(|| self.hint(p, 133.0)).flatten() {
                return Some(event);
            }
        }
        let places = focus.map_or_else(|| tiles(n, 164.0, 472.0), |k| focused(n, k));
        let mut open = None;
        for (i, place) in places.into_iter().enumerate() {
            let turn = match (stage, focus) {
                (Stage::Scanning, Some(k)) if i > k => Turn::Waiting,
                (Stage::Scanning | Stage::Cleaning, Some(k)) if i == k => Turn::Now,
                _ => Turn::Over,
            };
            let mut say = self.say(&w, i, turn, used.contains(&i));
            let g = &mut self.section.groups[i];
            let theme = g.theme.unwrap_or(p.theme);
            let bright = matches!(stage, Stage::Results | Stage::Done);
            let checked = stage == Stage::Results && !g.items.is_empty() && !g.soon;
            say.button = checked;
            let r = card(p, i, place, turn, bright, &theme, &say);
            let mut left = r.left() + 22.0;
            let top = r.top() + 28.0;
            if checked {
                let any = g.picked().next().is_some();
                if p.check_glass(("kart", i), r.left() + 28.0, top, g.on && any, &g.name, any) {
                    g.on = !g.on;
                }
                left += 28.0;
            }
            if turn != Turn::Now {
                // Adın sağında görsel durur; dar kartta altına kadar uzayabilir.
                let room = if turn == Turn::Over { r.width() - r.height().min(228.0) * 0.55 } else { r.width() - 22.0 };
                p.line(left, top, (r.left() + room - left).max(80.0), &g.name, p.st.m(15.5), faint(200));
            }
            if checked {
                let size = vec2(p.button_width(w.review, None) + 6.0, 32.0);
                let place = Rect::from_min_size(p.o + r.right_bottom().to_vec2() - size - Vec2::splat(12.0), size);
                if p.button_in(("incele", i), place, w.review, None, Kind::Glass, true) {
                    open = Some(i);
                }
            }
        }
        if let Some(i) = open {
            self.stage = Stage::Review(i);
            return None;
        }
        match stage {
            Stage::Scanning | Stage::Cleaning => {
                p.ui.ctx().request_repaint();
                if self.round(p, w.stop, Some(self.progress), true) {
                    self.ask = Some(if stage == Stage::Scanning { Ask::StopScan } else { Ask::StopClean });
                }
            }
            Stage::Results => {
                let any = !self.targets().is_empty();
                if self.round(p, w.run, None, any) {
                    return self.clean(None);
                }
                return self.over_button(p, LEFT);
            }
            _ => {
                if self.round(p, w.done, None, true) {
                    self.restart();
                    return Some(Event::Restarted);
                }
                let bw = p.button_width(w.show_log, None);
                if p.button("kayit", 1168.0 - bw, 110.0 - 15.0, w.show_log, None, Kind::Glass, true) {
                    self.log = true;
                }
            }
        }
        None
    }

    fn say(&self, w: &Words, i: usize, turn: Turn, used: bool) -> Say {
        let g: &Group = &self.section.groups[i];
        let found = |bytes, count| {
            if g.headline.none.is_empty() {
                amount(bytes, count, g.unit_or(&self.section.unit))
            } else {
                g.headline.text(bytes, count, !g.items.is_empty())
            }
        };
        let (picked, bytes) = (g.picked().count(), g.picked_bytes());
        let none = picked == 0 && !g.items.is_empty();
        let note = match () {
            () if g.items.is_empty() && !g.headline.quiet.is_empty() => g.headline.quiet.clone(),
            // Hiçbiri seçili değilse "0 dosya" yerine bulunanlar yazılır.
            () if none => w.unpicked.into(),
            () => g.note.clone(),
        };
        let all = if none { found(g.bytes(), g.items.len()) } else { found(bytes, picked) };
        let cleaned = self.cleaned.iter().find(|c| c.1 == g.name);
        let missed = self.missed.iter().find(|m| m.0 == i).map_or(0, |m| m.1);
        // Kart dardır: yapılamayan varsa "tamamlandı" demeye yer kalmaz.
        let after = Some(&g.after).filter(|a| self.stage == Stage::Done && !a.is_empty());
        let over = || match (missed, after) {
            (0, None) => w.finished.to_owned(),
            (0, Some(after)) => format!("{}, {after}", w.finished),
            (_, None) => w.partly.replace("{}", &missed.to_string()),
            (_, Some(after)) => format!("{missed} {}, {after}", w.failed),
        };
        let (big, small) = match (self.stage, cleaned) {
            _ if g.soon => (w.soon.into(), g.note.clone()),
            (Stage::Done, Some(c)) => (found(c.2, c.3), over()),
            // Satırların işareti kalkmıştır; kaç tane olduğu yine de bilinir.
            (Stage::Done, None) if missed > 0 => (found(g.bytes(), missed), w.failed.into()),
            (Stage::Done, None) | (Stage::Cleaning, _) if !g.items.is_empty() && !used => (all, w.skipped.into()),
            (Stage::Cleaning, _) if used && self.is_over(i) => match picked.saturating_sub(missed) {
                0 => (all, w.failed.into()),
                done => (found(bytes, done), over()),
            },
            (Stage::Cleaning, _) if used => (all, w.waiting.into()),
            _ => (all, note),
        };
        let busy = match self.stage {
            Stage::Scanning => [g.busy[0].clone(), self.sight.clone()],
            _ => [g.busy[1].clone(), big.clone()],
        };
        Say { big, small, busy, quiet: g.soon || turn == Turn::Waiting, button: false }
    }

    /// Çalışırken büyük olmayan kart ya bitmiştir ya da sırasını bekler.
    fn is_over(&self, i: usize) -> bool {
        let used = self.section.groups.iter().enumerate().filter(|(_, g)| g.on && g.picked().next().is_some()).map(|(i, _)| i);
        let used: Vec<usize> = used.collect();
        self.share(&used, used.iter().position(|u| *u == i).unwrap_or_default()) >= 1.0
    }
}

/// Kartın kendisini, görselini ve yazılarını çizer; o anki yerini döndürür. Yer, ışık ve görsel hedefe kayarak gider.
fn card(p: &Pen, i: usize, place: Rect, turn: Turn, bright: bool, theme: &Theme, say: &Say) -> Rect {
    let id = p.ui.id().with(("ozet-karti", i));
    let go = |salt: &str, to: f32| glide(p.ui, id.with(salt), to, SLIDE);
    let min = pos2(go("x", place.left()), go("y", place.top()));
    let r = Rect::from_min_size(min, vec2(go("w", place.width()), go("h", place.height())));
    let on = |yes: bool| yes as u8 as f32;
    let (now, over, full) = (go("sira", on(turn == Turn::Now)), go("bitti", on(turn == Turn::Over)), go("parlak", on(bright || turn == Turn::Now)));
    let area = Rect::from_min_size(p.o + r.min.to_vec2(), r.size());

    p.panel(area, CORNER, 30, 14, 0);
    // Görselin yeri: beklerken ortada, sırası gelince büyük kartın ortasında, bitince sağ üst köşede.
    let tall = ((r.height() - LOW) / (TALL - LOW)).clamp(0.0, 1.0);
    let roomy = ((r.width() - 211.0) / 130.0).clamp(0.0, 1.0);
    let wait = pos2(r.center().x, r.top() + r.height() + 28.0 - tall * 221.0);
    let busy = pos2(r.center().x, r.top() + r.height() * 0.53);
    let done = pos2(r.right() - 6.0 - 25.0 * roomy, r.top() + 36.0 + 12.0 * roomy);
    let mid = wait.lerp(done, over).lerp(busy, now);
    let size = lerp(lerp(318.0, 212.0, over), 276.0, now);
    let lit = |c, a: f32| crate::widgets::color(c).gamma_multiply(a);
    // Işık: bitende sağ kenar boyunca aşağı iner, büyük kartta nesnenin çevresindedir.
    let near = lit(mix(theme.glow[0], [1.0; 3], 0.12), 0.75 * over * (1.0 - now) * (0.3 + 0.7 * full));
    let tail = pos2(r.right(), r.top() + r.height() * 0.62);
    p.glow(area, CORNER, tail, vec2(1.0, 0.95) * r.height().min(260.0) * 1.05, near);
    if now > 0.0 {
        let base = lit(mix(theme.accent, [1.0; 3], 0.08), now);
        panel(p.ui, area, CORNER, between(Color32::TRANSPARENT, base, 0.12), base, 0);
        p.glow(area, CORNER, busy, Vec2::splat(size * 0.92), lit(mix(theme.accent, [1.0; 3], 0.2), 0.85 * now));
    }
    p.figure(area, CORNER, mid, size, theme, 0.55 + 0.45 * full, turn == Turn::Now);
    p.panel(area, CORNER, 0, 0, (54.0 + 60.0 * now) as u8);

    if now > 0.0 {
        let room = r.width() - 60.0;
        let title = 37.0 * (room / p.width(&say.busy[0], p.st.b(37.0)).max(1.0)).min(1.0);
        let ink = |c: Color32| c.gamma_multiply(now * now);
        p.text(r.center().x, r.top() + 50.0, Align2::CENTER_CENTER, &say.busy[0], p.st.b(title), ink(WHITE));
        p.centered(r.center().x, r.bottom() - 34.0, room, &say.busy[1], p.st.r(16.0), ink(Color32::from_black_alpha(150)));
    }
    let shown = over * (1.0 - now) * if say.quiet { 0.6 } else { 1.0 };
    if shown > 0.0 {
        // Yazı kartın varacağı ene göre bölünür, kayarken satır atlamaz.
        let review = if say.button { 104.0 } else { 22.0 };
        let room = place.width() - 44.0;
        let small = place.width() - 22.0 - review;
        let size = 16.0 * (small / p.width(&say.small, p.st.r(16.0)).max(1.0)).clamp(0.8, 1.0);
        p.line(r.left() + 22.0, r.bottom() - 34.0, small, &say.small, p.st.r(size), faint(178).gamma_multiply(shown));
        p.risen(r.left() + 22.0, r.bottom() - 51.0, room, &say.big, 31.0, WHITE.gamma_multiply(shown));
    }
    r
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Kaç kartın kaçar kaçar dizileceği.
fn rows(n: usize) -> &'static [usize] {
    match n {
        0 => &[],
        1 => &[1],
        2 => &[2],
        3 => &[3],
        4 => &[2, 2],
        5 => &[3, 2],
        _ => &[3, 3],
    }
}

/// Eşit kartlar.
pub(super) fn tiles(n: usize, top: f32, height: f32) -> Vec<Rect> {
    let rows = rows(n);
    let count = rows.len().max(1) as f32;
    // Tek satırlık sonuçta kartlar bütün yüksekliğe uzamasın.
    let h = ((height - GAP * (count - 1.0)) / count).min(250.0);
    let y0 = top + (height - h * count - GAP * (count - 1.0)) / if count > 1.0 { 2.0 } else { 3.0 };
    let mut out = Vec::new();
    for (j, cols) in rows.iter().enumerate() {
        let w = ((WIDE - GAP * (*cols as f32 - 1.0)) / *cols as f32).min(522.0);
        let used = w * *cols as f32 + GAP * (*cols as f32 - 1.0);
        for i in 0..*cols {
            let min = pos2(LEFT + (WIDE - used) / 2.0 + i as f32 * (w + GAP), y0 + j as f32 * (h + GAP));
            out.push(Rect::from_min_size(min, vec2(w, h)));
        }
    }
    out.truncate(n);
    out
}

/// `k` numaralı kart büyükken kartların yeri. Onun satırı yüksektir; iki kartlık öteki satır ona göre bölünür.
fn focused(n: usize, k: usize) -> Vec<Rect> {
    let rows = rows(n);
    let mut out = Vec::new();
    let (mut first, mut lean) = (0, 0.5);
    for cols in rows {
        if (first..first + cols).contains(&k) && *cols > 1 {
            lean = (k - first) as f32 / (*cols - 1) as f32;
        }
        first += cols;
    }
    let mut first = 0;
    let mut y = if rows.len() > 1 { 72.0 } else { 72.0 + (LOW + GAP) / 2.0 };
    for cols in rows {
        let (cols, last) = (*cols, first + cols);
        let room = WIDE - GAP * (cols as f32 - 1.0);
        let mine = (first..last).contains(&k);
        let (small, large) = ((room - FOCUS) / (cols as f32 - 1.0).max(1.0), FOCUS);
        let h = if mine { TALL } else { LOW };
        let mut x = LEFT;
        for i in 0..cols {
            let w = match (mine, cols) {
                (true, 1) => WIDE,
                (true, _) => {
                    if first + i == k {
                        large
                    } else {
                        small
                    }
                }
                (false, 2) => lerp(large, small, if i == 0 { lean } else { 1.0 - lean }),
                (false, _) => room / cols as f32,
            };
            out.push(Rect::from_min_size(pos2(x, y), vec2(w, h)));
            x += w + GAP;
        }
        y += h + GAP;
        first = last;
    }
    out.truncate(n);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::data::{Headline, Item, Section};
    use crate::Icon;

    #[test]
    fn a_card_counts_only_what_was_done() {
        let mut s = Section::new(Theme::GREEN, "T", "");
        s.summary = true;
        let rows = |n: usize| (0..n).map(|_| Item::new("a", "", 0)).collect();
        let headline = Headline::count(["none", ""], "{} update", "{} updates");
        s.groups = [3, 2, 1].map(|n| Group { headline: headline.clone(), ..Group::new(Icon::Up, n.to_string(), "", "", rows(n)) }).into();
        let mut f = Flow::new(s);
        f.stage = Stage::Cleaning;
        let words = Words::default();
        let say = |f: &Flow, i| {
            let say = f.say(&words, i, Turn::Over, true);
            (say.big, say.small)
        };
        let text = |big: &str, small: &str| (big.to_owned(), small.to_owned());
        f.show_work(vec![(0, 1.0), (1, 1.0), (2, 0.0)], 2);
        f.missed = vec![(0, 2), (1, 2)];
        assert_eq!(say(&f, 0), text("1 update", "tamamlandı, 2 yapılamadı"));
        assert_eq!([say(&f, 1), say(&f, 2)], [text("2 updates", "yapılamadı"), text("1 update", "bekliyor…")]);
        // Bitince de öyle.
        for (g, stayed) in [(0, 2), (1, 2)] {
            f.section.groups[g].items.iter_mut().take(stayed).for_each(|i| i.picked = false);
        }
        f.clean_done();
        assert_eq!(say(&f, 0), text("1 update", "tamamlandı, 2 yapılamadı"));
        assert_eq!([say(&f, 1), say(&f, 2)], [text("2 updates", "yapılamadı"), text("1 update", "tamamlandı")]);
    }

    fn apart(all: &[Rect], low: f32) {
        for (i, a) in all.iter().enumerate() {
            assert!(a.left() >= LEFT - 0.1 && a.right() <= LEFT + WIDE + 0.1 && a.bottom() <= low + 0.1, "{a:?}");
            assert!(all[..i].iter().all(|b| !a.shrink(1.0).intersects(*b)));
        }
    }

    #[test]
    fn tiles_stay_inside_and_apart() {
        for n in 0..=6 {
            let t = tiles(n, 200.0, 476.0);
            assert_eq!(t.len(), n);
            apart(&t, 676.0);
        }
    }

    #[test]
    fn the_card_at_work_is_the_largest() {
        for n in 1..=6 {
            for k in 0..n {
                let all = focused(n, k);
                assert_eq!(all.len(), n);
                apart(&all, super::super::PAGE[1] - 70.0);
                assert!(all.iter().enumerate().all(|(i, r)| i == k || r.area() < all[k].area()));
            }
        }
        // Ölçüler: ortadaki kart büyükken alttaki iki kart eşittir.
        let mid = focused(5, 1);
        assert_eq!((mid[1].width(), mid[3].width(), mid[4].width()), (600.0, 522.0, 522.0));
    }
}
