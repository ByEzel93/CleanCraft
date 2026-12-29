//! Sayfaların ortak parçaları: yazı, cam panel, küçük düğme, onay kutusu.

use crate::widgets::{color, draw, drift, fade, focus_ring, info, texture, SidebarButton};
use crate::{Icon, Image, Theme};
use egui::epaint::{Mesh, Vertex};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Id, Pos2, Rect, Response, Sense, Shape, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType};

pub(crate) const WHITE: Color32 = Color32::WHITE;
pub(crate) fn faint(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}

/// Düğme ve uyarı yazıları. Kendi dilin için alanları değiştir.
#[derive(Clone, Debug)]
pub struct Words {
    pub scan: &'static str,
    pub stop: &'static str,
    pub run: &'static str,
    pub start_over: &'static str,
    pub back: &'static str,
    pub review: &'static str,
    pub review_remove: &'static str,
    pub done: &'static str,
    pub review_rest: &'static str,
    pub show_log: &'static str,
    pub hide_log: &'static str,
    /// Biten temizliği geri alır.
    pub put_back: &'static str,
    pub search: &'static str,
    pub smart: &'static str,
    pub all: &'static str,
    pub none: &'static str,
    pub by_size: &'static str,
    pub by_name: &'static str,
    pub selected: &'static str,
    pub nothing: &'static str,
    pub waiting: &'static str,
    pub scanning: &'static str,
    pub running: &'static str,
    pub skipped: &'static str,
    pub finished: &'static str,
    /// Bir kısmı yapılamayan iş; `{}` kaç tane olduğudur.
    pub partly: &'static str,
    pub failed: &'static str,
    pub other_items: &'static str,
    pub system_item: &'static str,
    /// Kalması gereken ama içinden seçilebilen klasör.
    pub open_it: &'static str,
    pub used: &'static str,
    pub new: &'static str,
    pub cancel: &'static str,
    pub keep_going: &'static str,
    pub stop_scan: [&'static str; 2],
    pub stop_clean: [&'static str; 2],
    pub reset: [&'static str; 2],
    pub no_tools: &'static str,
    pub tools_found: &'static str,
    pub favourites: &'static str,
    pub other_tools: &'static str,
    pub star: &'static str,
    pub unstar: &'static str,
    pub soon: &'static str,
    pub reveal: &'static str,
    pub open: &'static str,
    pub look: &'static str,
    pub ignore: &'static str,
    pub pick: &'static str,
    pub unpick: &'static str,
    pub by_date: &'static str,
    /// Süzgeçsiz liste.
    pub everything: &'static str,
    pub sort_by: &'static str,
    pub select_by: &'static str,
    pub show_by: &'static str,
    /// Seçim, listedeki seçeneklerden hiçbirine uymuyor.
    pub own_choice: &'static str,
    /// Kartta bir şey var ama hiçbiri seçili değil.
    pub unpicked: &'static str,
    /// Alttaki toplam; `{}` yerine "3 öğe" yazılır.
    pub picked: &'static str,
    /// Hiçbir şey seçili değilken alttaki yazı.
    pub none_picked: &'static str,
    /// Disk haritasında sayılanlar: "43 öğe".
    pub items: &'static str,
    /// Haritanın ileri düğmesi.
    pub forward: &'static str,
    /// Boş bir listenin iki satırı.
    pub in_order: [&'static str; 2],
    pub info: &'static str,
    pub inside: &'static str,
    /// Temizlemeden önce kapanması iyi olan uygulamaların üstündeki yazı.
    pub apps_open: &'static str,
    pub quit: &'static str,
    pub quit_all: &'static str,
    pub quitting: &'static str,
    /// Kapanması istendi ama açık kaldı.
    pub stays_open: &'static str,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            scan: "Tara",
            stop: "Durdur",
            run: "Çalıştır",
            start_over: "Baştan Başla",
            back: "Geri",
            review: "İncele",
            review_remove: "İncele ve Kaldır",
            done: "Bitti",
            review_rest: "Kalanları İncele",
            show_log: "Kaydı Göster",
            hide_log: "Kaydı Gizle",
            put_back: "Geri Al",
            search: "Ara…",
            smart: "Akıllıca",
            all: "Tümü",
            none: "Hiçbiri",
            by_size: "Boyut",
            by_name: "Ad",
            selected: "Seçilen",
            nothing: "Aramana uyan bir şey yok",
            waiting: "bekliyor…",
            scanning: "taranıyor…",
            running: "yapılıyor…",
            skipped: "atlandı",
            finished: "tamamlandı",
            partly: "tamamlandı, {} yapılamadı",
            failed: "yapılamadı",
            other_items: "Diğer öğeler",
            system_item: "Sistemin çalışması için gerekli, kaldırılamaz.",
            open_it: "Bu klasör kalır; açıp içinden seçebilirsin.",
            used: "kullanılıyor",
            new: "Yeni",
            cancel: "Vazgeç",
            keep_going: "Devam Et",
            stop_scan: ["Tarama bitmeden durdurulsun mu?", "Durdurursan sonuçlar eksik kalır."],
            stop_clean: ["Çalışan işler durdurulsun mu?", "Bazı öğeler temizlenmeden kalır."],
            reset: ["Sonuçlar silinip baştan başlansın mı?", "Şu anki tarama sonuçları kaydedilmez."],
            no_tools: "Aramana uyan araç yok. Başka bir kelime dene.",
            tools_found: "{} araç bulundu",
            favourites: "Sık Kullanılanlar",
            other_tools: "Öbür Araçlar",
            star: "Sık kullanılanlara ekle",
            unstar: "Sık kullanılanlardan çıkar",
            soon: "Yakında",
            reveal: "Klasöründe Göster",
            open: "Aç",
            look: "Göz At",
            ignore: "Yok Say",
            pick: "Seç",
            unpick: "Seçimi Kaldır",
            by_date: "Tarih",
            everything: "Hepsi",
            sort_by: "Sırala:",
            select_by: "Seç:",
            show_by: "Göster:",
            own_choice: "Kendim",
            unpicked: "bulundu, hiçbiri seçili değil",
            picked: "{} seçildi",
            none_picked: "Seçili öğe yok",
            items: "öğe",
            forward: "İleri",
            in_order: ["Burada temizlenecek ya da düzeltilecek bir şey yok.", "Her şey yolunda."],
            info: "Bilgi Al",
            inside: "İçine Bak",
            apps_open: "Bu uygulamalar açık. Kapatırsan onlarınki de tam temizlenir:",
            quit: "Kapat",
            quit_all: "Hepsini Kapat",
            quitting: "kapanıyor…",
            stays_open: "Kapanmadı",
        }
    }
}

/// Yazı tipleri ve sözcükler. Varsayılan, egui'nin kendi yazı tipidir.
#[derive(Clone, Debug)]
pub struct Style {
    pub light: FontFamily,
    pub regular: FontFamily,
    pub medium: FontFamily,
    pub semibold: FontFamily,
    /// Pencerenin alt köşelerinin yarıçapı; karartma perdesi buna uyar.
    pub corner: f32,
    pub words: Words,
}

impl Default for Style {
    fn default() -> Self {
        let f = FontFamily::Proportional;
        Self { light: f.clone(), regular: f.clone(), medium: f.clone(), semibold: f, corner: 0.0, words: Words::default() }
    }
}

impl Style {
    pub(crate) fn l(&self, s: f32) -> FontId {
        FontId::new(s, self.light.clone())
    }
    pub(crate) fn r(&self, s: f32) -> FontId {
        FontId::new(s, self.regular.clone())
    }
    pub(crate) fn m(&self, s: f32) -> FontId {
        FontId::new(s, self.medium.clone())
    }
    pub(crate) fn b(&self, s: f32) -> FontId {
        FontId::new(s, self.semibold.clone())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    White,
    Glass,
}

/// Bir sayfanın kalemi; ölçüler sayfanın sol üst köşesine göredir.
pub(crate) struct Pen<'a> {
    pub ui: &'a mut Ui,
    pub o: Pos2,
    pub st: &'a Style,
    pub theme: Theme,
}

/// Aynı görünen resimler tek kez çizilip paylaşılır.
pub(crate) fn stamp(ui: &Ui, key: String, rect: Rect, make: impl FnOnce() -> Image) {
    draw(ui, Id::new(("buton3d", &key)), key, rect, make);
}

/// Cam panel: köşe kalıbı her boya gerilir, renk yukarıdan aşağı geçer.
pub(crate) fn panel(ui: &Ui, rect: Rect, radius: f32, top: Color32, bottom: Color32, line: u8) {
    if top.a() > 0 || bottom.a() > 0 {
        sliced(ui, rect, radius, false, |t| between(top, bottom, t.y));
    }
    if line > 0 {
        sliced(ui, rect, radius, true, |t| between(faint(line), faint(line / 2), t.y));
    }
}

/// Rengi soldan sağa geçen kutu.
pub(crate) fn wash(ui: &Ui, rect: Rect, radius: f32, [left, right]: [Color32; 2]) {
    sliced(ui, rect, radius, false, |t| between(left, right, t.x));
}

/// Yalnızca dış çizgi.
pub(crate) fn outline(ui: &Ui, rect: Rect, radius: f32, c: Color32) {
    sliced(ui, rect, radius, true, |_| c);
}

pub(crate) fn between(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from(egui::Rgba::from(a) * (1.0 - t) + egui::Rgba::from(b) * t)
}

/// Köşe kalıbını kutunun boyuna gerer; `look` her köşe noktasının (0..1) rengini verir.
fn sliced(ui: &Ui, rect: Rect, radius: f32, outline: bool, look: impl Fn(Vec2) -> Color32) {
    let radius = radius.min(rect.width() / 2.0 - 2.0).min(rect.height() / 2.0 - 2.0).max(1.0);
    let scale = ui.ctx().pixels_per_point();
    let id = Id::new(("buton3d-kalip", (radius * 8.0) as i32, (scale * 8.0) as i32, outline));
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let i = crate::mask(radius, scale, outline);
        let img = egui::ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.rgba);
        let t = ui.ctx().load_texture("kalip", img, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let c = radius + 1.0;
    let k = c / (radius * 2.0 + 4.0);
    let xs = [(rect.left(), 0.0), (rect.left() + c, k), (rect.right() - c, 1.0 - k), (rect.right(), 1.0)];
    let ys = [(rect.top(), 0.0), (rect.top() + c, k), (rect.bottom() - c, 1.0 - k), (rect.bottom(), 1.0)];
    let mut mesh = Mesh::with_texture(tex.id());
    for (y, v) in ys {
        for (x, u) in xs {
            let pos = pos2(x, y);
            mesh.vertices.push(Vertex { pos, uv: pos2(u, v), color: look((pos - rect.min) / rect.size().max(Vec2::splat(1.0))) });
        }
    }
    for j in 0..3u32 {
        for i in 0..3u32 {
            let n = j * 4 + i;
            mesh.indices.extend([n, n + 1, n + 4, n + 1, n + 5, n + 4]);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// Yuvarlak köşeli kutudan taşmayan resim: çokgen iki kutunun kesişimidir.
fn inlay(ui: &Ui, frame: Rect, radius: f32, at: Rect, image: egui::TextureId, tint: Color32) {
    let mut shape = Vec::with_capacity(48);
    let (r, inner) = (radius - 0.5, frame.shrink(radius));
    for (corner, turn) in [(inner.right_bottom(), 0.0), (inner.left_bottom(), 1.0), (inner.left_top(), 2.0), (inner.right_top(), 3.0)] {
        shape.extend((0..=9).map(|k| corner + Vec2::angled((turn + k as f32 / 9.0) * std::f32::consts::FRAC_PI_2) * r));
    }
    let inside: [&dyn Fn(Pos2) -> f32; 4] = [&|p| p.x - at.left(), &|p| at.right() - p.x, &|p| p.y - at.top(), &|p| at.bottom() - p.y];
    for side in inside {
        let whole = std::mem::take(&mut shape);
        for (i, b) in whole.iter().enumerate() {
            let a = whole[(i + whole.len() - 1) % whole.len()];
            let (da, db) = (side(a), side(*b));
            if (da < 0.0) != (db < 0.0) {
                shape.push(a.lerp(*b, da / (da - db)));
            }
            if db >= 0.0 {
                shape.push(*b);
            }
        }
    }
    let mut mesh = Mesh::with_texture(image);
    for pos in &shape {
        mesh.vertices.push(Vertex { pos: *pos, uv: ((*pos - at.min) / at.size()).to_pos2(), color: tint });
    }
    for i in 2..shape.len() as u32 {
        mesh.indices.extend([0, i - 1, i]);
    }
    if !mesh.indices.is_empty() {
        ui.painter().add(Shape::mesh(mesh));
    }
}

pub(crate) fn mixed(theme: &Theme, k: f32, alpha: f32) -> Color32 {
    let c = theme.tint.map(|v| v * k);
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(alpha))
}

impl<'a> Pen<'a> {
    pub fn new(ui: &'a mut Ui, o: Pos2, st: &'a Style, theme: Theme) -> Self {
        Self { ui, o, st, theme }
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.o + vec2(x, y), vec2(w, h))
    }

    pub fn text(&self, x: f32, y: f32, align: Align2, s: &str, font: FontId, c: Color32) -> Rect {
        self.ui.painter().text(self.o + vec2(x, y), align, s, font, c)
    }

    /// Satırlara bölerek yazar; yüksekliği döndürür. `rows` aşılırsa "…" konur.
    #[allow(clippy::too_many_arguments)]
    pub fn wrapped(&self, x: f32, y: f32, w: f32, rows: usize, pitch: f32, s: &str, font: FontId, c: Color32) -> f32 {
        let mut job = LayoutJob::single_section(s.to_owned(), TextFormat { font_id: font, color: c, line_height: Some(pitch), ..Default::default() });
        job.wrap = TextWrapping { max_width: w, max_rows: rows, break_anywhere: rows == 1, ..Default::default() };
        let g = self.ui.painter().layout_job(job);
        let h = g.size().y;
        self.ui.painter().galley(self.o + vec2(x, y), g, c);
        h
    }

    /// Tek satır; sığmazsa kısaltır. `y` orta çizgidir.
    pub fn line(&self, x: f32, y: f32, w: f32, s: &str, font: FontId, c: Color32) {
        let pitch = font.size * 1.3;
        self.wrapped(x, y - pitch / 2.0, w, 1, pitch, s, font, c);
    }

    pub fn panel(&self, r: Rect, radius: f32, top: u8, bottom: u8, line: u8) {
        panel(self.ui, r, radius, faint(top), faint(bottom), line);
    }

    pub fn badge(&self, x: f32, y: f32, size: f32, theme: &Theme, icon: Icon) {
        let s = self.ui.ctx().pixels_per_point();
        let r = Rect::from_center_size(self.o + vec2(x, y), Vec2::splat(size + 8.0));
        stamp(self.ui, format!("rozet{:?}{:?}{icon:?}{size}{s}", theme.glow, theme.icon), r, || crate::badge(theme, icon, size, s));
    }

    /// Renkli nesne; `emblem` sağ altındaki küçük işarettir.
    pub fn object(&self, x: f32, y: f32, size: f32, theme: &Theme, icon: Icon, emblem: Option<Icon>) {
        let s = self.ui.ctx().pixels_per_point();
        let r = Rect::from_center_size(self.o + vec2(x, y), Vec2::splat(size + 6.0));
        stamp(self.ui, format!("nesne{:?}{:?}{icon:?}{emblem:?}{size}{s}", theme.tint, theme.accent), r, || crate::object(theme, icon, emblem, size, s));
    }

    pub fn icon(&self, x: f32, y: f32, size: f32, icon: Icon, tint: Option<crate::Rgb>) {
        let s = self.ui.ctx().pixels_per_point();
        let r = Rect::from_center_size(self.o + vec2(x, y), Vec2::splat(size));
        stamp(self.ui, format!("simge{icon:?}{size}{s}{tint:?}"), r, || crate::icon_only(icon, size, s, tint));
    }

    /// Küçük resim: ortasından kare kesilir, köşeleri yuvarlanır.
    pub fn photo(&self, x: f32, y: f32, size: f32, picture: egui::load::SizedTexture) {
        let r = Rect::from_center_size(self.o + vec2(x, y), Vec2::splat(size));
        let part = Vec2::splat(picture.size.min_elem()) / picture.size;
        let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
        egui::Image::from_texture(picture).uv(uv).corner_radius(7.0).paint_at(self.ui, r);
    }

    /// Dosya ya da uygulama simgesi, olduğu gibi.
    pub fn image(&self, x: f32, y: f32, size: f32, image: egui::load::SizedTexture) {
        let r = Rect::from_center_size(self.o + vec2(x, y), Vec2::splat(size));
        egui::Image::from_texture(image).paint_at(self.ui, r);
    }

    /// Bölümün büyük görseli, kutuyla kesilerek. `alpha` 1'den küçükse soluktur.
    #[allow(clippy::too_many_arguments)]
    pub fn figure(&self, frame: Rect, radius: f32, mid: Pos2, size: f32, theme: &Theme, alpha: f32, lively: bool) {
        /// Boyu değişirken yeniden çizilmesin diye hep bu boyda durur.
        const SIDE: f32 = 318.0;
        let s = self.ui.ctx().pixels_per_point();
        let key = format!("gorsel{:?}{:?}{SIDE}{s}", theme.glow, theme.icon);
        let image = texture(self.ui, Id::new(("buton3d", &key)), key, || crate::hero(theme, SIDE, s));
        let (dy, zoom) = self.float(lively);
        let at = Rect::from_center_size(self.o + mid.to_vec2() + vec2(0.0, dy), Vec2::splat(size * zoom));
        inlay(self.ui, frame, radius, at, image.id(), WHITE.gamma_multiply(alpha));
    }

    /// Kutuyla kesilen yumuşak ışık; `half` ortasından kenarına uzaklıktır.
    pub fn glow(&self, frame: Rect, radius: f32, mid: Pos2, half: Vec2, c: Color32) {
        const SIDE: usize = 96;
        if c.a() == 0 {
            return;
        }
        let image = texture(self.ui, Id::new("buton3d-isik"), "isik".into(), || {
            let edge = |v: usize| (v as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let level = |i: usize| crate::canvas::smooth(1.0, 0.0, edge(i % SIDE).hypot(edge(i / SIDE)));
            let rgba = (0..SIDE * SIDE).flat_map(|i| [255, 255, 255, (level(i) * 255.0) as u8]).collect();
            Image { width: SIDE, height: SIDE, rgba }
        });
        inlay(self.ui, frame, radius, Rect::from_center_size(self.o + mid.to_vec2(), half * 2.0), image.id(), c);
    }

    /// Süzülen görselin o anki yüksekliği ve büyüklüğü.
    fn float(&self, lively: bool) -> (f32, f32) {
        if !lively {
            return (0.0, 1.0);
        }
        let t = self.ui.input(|i| i.time) as f32;
        ((t * 2.2).sin() * 5.0, 1.0 + 0.018 * (t * 3.1).sin())
    }

    /// Ortalı tek satır; sığmazsa kısaltır.
    pub fn centered(&self, x: f32, y: f32, w: f32, s: &str, font: FontId, c: Color32) {
        let wide = self.width(s, font.clone()).min(w);
        self.line(x - wide / 2.0, y, w, s, font, c);
    }

    /// Altı `y`ye oturan büyük yazı: sığmazsa iki satıra bölünür, yine sığmazsa küçülür.
    pub fn risen(&self, x: f32, y: f32, w: f32, s: &str, mut size: f32, c: Color32) {
        let lay = |size: f32| {
            let look = TextFormat { font_id: self.st.b(size), color: c, line_height: Some(size * 1.24), ..Default::default() };
            let mut job = LayoutJob::single_section(s.to_owned(), look);
            job.wrap = TextWrapping { max_width: w, ..Default::default() };
            self.ui.painter().layout_job(job)
        };
        let widest = s.split_whitespace().map(|word| self.width(word, self.st.b(size))).fold(1.0, f32::max);
        size *= (w / widest).min(1.0);
        let mut galley = lay(size);
        while galley.rows.len() > 2 && size > 14.0 {
            size -= 1.0;
            galley = lay(size);
        }
        self.ui.painter().galley(self.o + vec2(x, y - galley.size().y), galley, c);
    }

    /// Büyük 3D görsel; hafifçe süzülür.
    pub fn hero(&self, x: f32, y: f32, size: f32, lively: bool) {
        let s = self.ui.ctx().pixels_per_point();
        let (dy, zoom) = self.float(lively);
        let r = Rect::from_center_size(self.o + vec2(x, y + dy), Vec2::splat(size * zoom));
        let theme = self.theme;
        stamp(self.ui, format!("gorsel{:?}{:?}{size}{s}", theme.glow, theme.icon), r, || crate::hero(&theme, size, s));
    }

    pub fn width(&self, s: &str, font: FontId) -> f32 {
        self.ui.painter().layout_no_wrap(s.to_owned(), font, WHITE).size().x
    }

    /// Sığmıyorsa baştan kısaltır; sonu okunur kalır.
    pub fn ending(&self, s: &str, font: FontId, w: f32) -> String {
        if self.width(s, font.clone()) <= w {
            return s.to_owned();
        }
        let starts: Vec<usize> = s.char_indices().map(|c| c.0).collect();
        // Baştan ne kadar çok atılırsa o kadar kısalır, o yüzden yer ikiye bölerek bulunur.
        let cut = starts.partition_point(|i| self.width(&format!("…{}", &s[*i..]), font.clone()) > w);
        format!("…{}", starts.get(cut).map_or("", |i| &s[*i..]))
    }

    /// Küçük düğmenin genişliği.
    pub fn button_width(&self, label: &str, icon: Option<Icon>) -> f32 {
        self.width(label, self.st.m(14.0)) + 20.0 + if icon.is_some() { 22.0 } else { 0.0 }
    }

    pub fn button(&mut self, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, label: &str, icon: Option<Icon>, kind: Kind, on: bool) -> bool {
        let r = self.rect(x, y, self.button_width(label, icon), 30.0);
        self.button_in(salt, r, label, icon, kind, on)
    }

    /// Yeri ve boyu verilen düğme; yazısı ortada durur.
    pub fn button_in(&mut self, salt: impl std::hash::Hash + std::fmt::Debug, r: Rect, label: &str, icon: Option<Icon>, kind: Kind, on: bool) -> bool {
        let id = self.ui.id().with(("dugme", salt));
        let resp = self.ui.interact(r, id, if on { Sense::click() } else { Sense::hover() });
        info(&resp, on, label);
        let look = fade(self.ui, &resp);
        let lift = (look.hover * 24.0) as u8;
        let r2 = Rect::from_center_size(r.center(), r.size() * (1.0 - 0.04 * look.press));
        let dimmed = |c: Color32| if on { c } else { c.gamma_multiply(0.4) };
        let ink = match kind {
            Kind::White => {
                let c = dimmed(faint(225 + lift));
                panel(self.ui, r2, 8.0, c, c, 0);
                Color32::from_rgb(28, 20, 40)
            }
            Kind::Glass => {
                panel(self.ui, r2, 8.0, dimmed(faint(40 + lift)), dimmed(faint(26 + lift)), if on { 60 } else { 24 });
                WHITE
            }
        };
        let mut tx = r2.left() + (r.width() - self.button_width(label, icon)) / 2.0 + 10.0;
        if let Some(i) = icon {
            let mid = pos2(tx + 7.0, r2.center().y);
            self.icon(mid.x - self.o.x, mid.y - self.o.y, 17.0, i, None);
            tx += 22.0;
        }
        self.ui.painter().text(pos2(tx, r2.center().y), Align2::LEFT_CENTER, label, self.st.m(14.0), dimmed(ink));
        focus_ring(self.ui, &resp, r, 8.0);
        if on {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        } else {
            false
        }
    }

    /// Zemini olmayan düğme; `y` ortasıdır.
    pub fn plain(&mut self, salt: &str, x: f32, y: f32, label: &str, icon: Icon) -> bool {
        let r = self.rect(x - 8.0, y - 15.0, self.width(label, self.st.m(14.5)) + 38.0, 30.0);
        let resp = self.ui.interact(r, self.ui.id().with(("duz", salt)), Sense::click());
        info(&resp, true, label);
        let look = fade(self.ui, &resp);
        panel(self.ui, r, 8.0, faint((26.0 * look.hover) as u8), faint((18.0 * look.hover) as u8), 0);
        let ink = faint(195 + (60.0 * look.hover) as u8);
        self.icon(x + 8.0, y + 1.0, 18.0, icon, Some([ink.a() as f32 / 255.0; 3]));
        self.text(x + 22.0, y, Align2::LEFT_CENTER, label, self.st.m(14.5), ink);
        focus_ring(self.ui, &resp, r, 8.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Sonuçların üstündeki geniş cam düğme; `(x, y)` ortasıdır.
    pub fn large(&mut self, salt: &str, x: f32, y: f32, label: &str) -> bool {
        let w = self.width(label, self.st.m(14.5)) + 32.0;
        let r = self.rect(x - w / 2.0, y - 20.0, w, 40.0);
        let resp = self.ui.interact(r, self.ui.id().with(("genis", salt)), Sense::click());
        info(&resp, true, label);
        let look = fade(self.ui, &resp);
        let lift = (look.hover * 24.0) as u8;
        let r2 = Rect::from_center_size(r.center(), r.size() * (1.0 - 0.04 * look.press));
        panel(self.ui, r2, 11.0, faint(46 + lift), faint(34 + lift), 70);
        self.ui.painter().text(r2.center(), Align2::CENTER_CENTER, label, self.st.m(14.5), WHITE);
        focus_ring(self.ui, &resp, r, 11.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Doluluk çubuğu: dolu olan soluk, onun kendiliğinden boşalmayacak ya da sözü edilen kısmı parlaktır.
    pub fn room(&self, x: f32, y: f32, w: f32, room: &super::Room) {
        let bar = self.rect(x, y, w, 6.0);
        let part = |share: f32| Rect::from_min_size(bar.min, vec2((w * share.clamp(0.0, 1.0)).max(6.0), 6.0));
        let g = self.ui.painter();
        g.rect_filled(bar, 3.0, faint(30));
        g.rect_filled(part(room.used), 3.0, faint(80));
        if room.used > room.spare {
            g.rect_filled(part(room.used - room.spare), 3.0, crate::widgets::color(crate::theme::mix(self.theme.accent, crate::theme::WHITE, 0.75)));
        }
    }

    /// Onay kutusu. `state`: 0 boş, 1 dolu, 0.5 karışık.
    pub fn check(&mut self, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, state: f32, label: &str, on: bool) -> bool {
        self.tick(salt, Rect::from_center_size(pos2(x, y), Vec2::splat(18.0)), false, state, label, on)
    }

    /// Kartların büyük onay kutusu: camdandır, dolunca renklenmez.
    pub fn check_glass(&mut self, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, on_card: bool, label: &str, on: bool) -> bool {
        self.tick(salt, Rect::from_center_size(pos2(x, y), Vec2::splat(24.0)), true, on_card as u8 as f32, label, on)
    }

    fn tick(&mut self, salt: impl std::hash::Hash + std::fmt::Debug, at: Rect, glass: bool, state: f32, label: &str, on: bool) -> bool {
        let r = at.translate(self.o.to_vec2());
        let (k, corner) = (r.width() / 18.0, if glass { 6.0 } else { 5.0 });
        let id = self.ui.id().with(("kutu", salt));
        let resp = self.ui.interact(r.expand(5.0), id, if on { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| {
            let mut i = WidgetInfo::labeled(WidgetType::Button, on, label);
            i.selected = Some(state > 0.0);
            i
        });
        let look = fade(self.ui, &resp);
        let fill = self.ui.ctx().animate_bool_with_time(resp.id.with("d"), state > 0.0, 0.12);
        let a = if on { 1.0 } else { 0.35 };
        panel(self.ui, r, corner, faint((28.0 * a + 26.0 * look.hover) as u8), faint((20.0 * a) as u8), (if glass { 50.0 } else { 110.0 } * a) as u8);
        if fill > 0.01 {
            if !glass {
                panel(self.ui, r, corner, mixed(&self.theme, 1.7, fill * a), mixed(&self.theme, 1.25, fill * a), 120);
            }
            let c = faint((255.0 * fill * a) as u8);
            let s = egui::Stroke::new(2.0 * k.sqrt(), c);
            let m = r.center();
            let p = if state < 0.99 {
                vec![m - vec2(4.0, 0.0) * k, m + vec2(4.0, 0.0) * k]
            } else {
                vec![m + vec2(-4.2, 0.2) * k, m + vec2(-1.2, 3.2) * k, m + vec2(4.4, -3.4) * k]
            };
            self.ui.painter().add(Shape::line(p, s));
        }
        focus_ring(self.ui, &resp, r, corner);
        if on {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        } else {
            false
        }
    }

    /// Dönen ya da dolan küçük halka (20 punto, 3 punto kalın).
    pub fn ring(&self, x: f32, y: f32, value: Option<f32>) {
        let m = self.o + vec2(x, y);
        let p = self.ui.painter();
        p.circle_stroke(m, 8.5, egui::Stroke::new(3.0_f32, faint(40)));
        let (from, len) = match value {
            Some(v) => (0.0, v.clamp(0.0, 1.0)),
            None => {
                self.ui.ctx().request_repaint();
                ((self.ui.input(|i| i.time) as f32).fract(), 0.28)
            }
        };
        if len > 0.0 {
            let points = (0..=32)
                .map(|i| {
                    let a = (from + len * i as f32 / 32.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    m + vec2(a.cos(), a.sin()) * 8.5
                })
                .collect();
            p.add(Shape::line(points, egui::Stroke::new(3.0_f32, color(self.theme.ring))));
        }
    }

    /// Arama kutusu.
    pub fn search(&mut self, x: f32, y: f32, w: f32, query: &mut String) {
        let r = self.rect(x, y, w, 38.0);
        self.panel(r, 11.0, 46, 40, 60);
        self.icon(x + 20.0, y + 19.5, 17.0, Icon::Search, None);
        let (font, id) = (self.st.r(15.0), self.ui.id().with("ara"));
        if query.is_empty() {
            self.text(x + 38.0, y + 19.0, Align2::LEFT_CENTER, self.st.words.search, self.st.r(15.0), faint(150));
        }
        let inner = self.rect(x + 34.0, y + 8.0, w - 44.0, 24.0);
        self.ui.scope_builder(UiBuilder::new().max_rect(inner).id_salt("ara"), |ui| {
            let v = ui.visuals_mut();
            v.extreme_bg_color = Color32::TRANSPARENT;
            v.selection.stroke = egui::Stroke::NONE;
            v.selection.bg_fill = faint(70);
            v.text_cursor.stroke.color = WHITE;
            for s in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                s.bg_stroke = egui::Stroke::NONE;
                s.bg_fill = Color32::TRANSPARENT;
            }
            ui.add(egui::TextEdit::singleline(query).id(id).font(font).text_color(WHITE).desired_width(w - 48.0))
        });
    }

    pub fn tag(&self, x: f32, y: f32, s: &str) {
        let w = self.width(s, self.st.b(11.0)) + 12.0;
        let r = self.rect(x, y, w, 17.0);
        panel(self.ui, r, 7.0, Color32::from_rgb(222, 93, 214), Color32::from_rgb(186, 62, 190), 70);
        self.ui.painter().text(r.center(), Align2::CENTER_CENTER, s, self.st.b(11.0), WHITE);
    }

    /// Arkadaki her şeyi karartır ve tıklamaları tutar. Boşluğa tıklanınca `true`.
    pub fn veil(&mut self, area: Rect, salt: &str) -> bool {
        let id = self.ui.id().with(("perde", salt));
        let r = self.ui.interact(area, id, Sense::click_and_drag());
        self.ground(area, Color32::from_black_alpha(120));
        r.clicked()
    }

    /// Bütün pencereyi tek renkle örter; alt köşeler pencereninkine uyar.
    pub fn ground(&self, area: Rect, c: Color32) {
        let feather = 1.0 / self.ui.ctx().pixels_per_point();
        self.ui.painter().add(Shape::mesh(ground(area, self.st.corner, feather, egui::TextureId::default(), |_| (egui::epaint::WHITE_UV, c))));
    }
}

/// Sayfa zemini: renkler yavaşça döner, takım değişince yumuşakça geçer.
pub fn backdrop(ui: &Ui, rect: Rect, theme: &Theme) {
    backdrop_rounded(ui, rect, theme, 0.0, true);
}

/// Alt köşeleri yuvarlak zemin; pencerenin altında saydam yer bırakan uygulamalar için. `lit` değilse büyük görselin
/// arkasındaki ışık söner.
pub fn backdrop_rounded(ui: &Ui, rect: Rect, theme: &Theme, radius: f32, lit: bool) {
    let lit = ui.ctx().animate_bool_with_time(Id::new("buton3d-isik-acik"), lit, 0.4);
    let id = Id::new("buton3d-zemin");
    let now = ui.input(|i| i.time);
    let (mut old, mut new, mut at) = ui.ctx().data(|d| d.get_temp::<(Theme, Theme, f64)>(id)).unwrap_or((*theme, *theme, now - 1.0));
    if new.glow != theme.glow {
        (old, new, at) = (new, *theme, now);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, (old, new, at)));
    let t = ((now - at) / 0.3).clamp(0.0, 1.0) as f32;
    // Renkler yavaşça döner: resim aynı kalır, ağın köşeleri kayar.
    let seconds = (drift(ui.ctx()) % crate::TURN_SECONDS as f64) as f32;
    let paint = |t: &Theme, alpha: f32| {
        let key = Id::new(("buton3d-zemin", format!("{:?}{:?}", t.glow, t.tint)));
        let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(key)).unwrap_or_else(|| {
            let i = crate::backdrop_colors(t, 300, 180);
            let img = egui::ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.rgba);
            let tex = ui.ctx().load_texture("zemin", img, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(key, tex.clone()));
            tex
        });
        ui.painter().add(Shape::mesh(ground(rect, radius, 1.0 / ui.ctx().pixels_per_point(), tex.id(), |at| {
            let [u, v] = crate::backdrop::turned(at.x, at.y, seconds);
            (pos2(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)), WHITE.gamma_multiply(alpha))
        })));
        if let Some(h) = crate::halo_color(t) {
            light(ui, rect, color(h).gamma_multiply(alpha * lit));
        }
    };
    if t < 1.0 {
        paint(&old, 1.0);
        ui.ctx().request_repaint();
    }
    paint(&new, t);
}

/// Pencereyi kaplayan ağ; `look` her noktanın (0..1) dokusunu ve rengini verir. Alt köşelerde satırlar yay boyunca içeri çekilir; kenar bir
/// piksel içinde saydamlaşır, böylece yay tırtıklı görünmez.
fn ground(rect: Rect, radius: f32, feather: f32, texture: egui::TextureId, look: impl Fn(Vec2) -> (Pos2, Color32)) -> Mesh {
    const NX: u32 = 24;
    const NY: u32 = 16;
    const ARC: u32 = 12;
    let radius = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
    let flat = rect.height() - radius;
    // (yükseklik, içeri çekilme, dışa bakan yön)
    let mut rows: Vec<(f32, f32, Vec2)> = (0..=NY).map(|j| (flat * j as f32 / NY as f32, 0.0, vec2(-1.0, 0.0))).collect();
    if radius > 0.0 {
        rows.extend((1..=ARC).map(|k| {
            let (s, c) = (k as f32 / ARC as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            (flat + radius * s, radius * (1.0 - c), vec2(-c, s))
        }));
    }
    let mut mesh = Mesh::with_texture(texture);
    let put = |mesh: &mut Mesh, pos: Pos2, solid: bool| {
        let (uv, color) = look((pos - rect.min) / rect.size());
        mesh.vertices.push(Vertex { pos, uv, color: if solid { color } else { Color32::TRANSPARENT } });
    };
    let count = rows.len() as u32;
    for (y, inset, _) in &rows {
        for i in 0..=NX {
            let x = inset + (rect.width() - 2.0 * inset) * i as f32 / NX as f32;
            put(&mut mesh, rect.min + vec2(x, *y), true);
        }
    }
    let quad = |mesh: &mut Mesh, a: u32, b: u32, c: u32, d: u32| mesh.indices.extend([a, b, c, b, d, c]);
    for j in 0..count - 1 {
        for i in 0..NX {
            let n = j * (NX + 1) + i;
            quad(&mut mesh, n, n + 1, n + NX + 1, n + NX + 2);
        }
    }
    if radius > 0.0 {
        // Dış kenar: sol yay, alt çizgi, sağ yay.
        let left = (NY..count).map(|j| (j * (NX + 1), rows[j as usize].2));
        let bottom = (1..NX).map(|i| ((count - 1) * (NX + 1) + i, vec2(0.0, 1.0)));
        let right = (NY..count).rev().map(|j| (j * (NX + 1) + NX, vec2(-rows[j as usize].2.x, rows[j as usize].2.y)));
        let edge: Vec<(u32, Vec2)> = left.chain(bottom).chain(right).collect();
        let first = mesh.vertices.len() as u32;
        for (n, out) in &edge {
            let pos = mesh.vertices[*n as usize].pos + *out * feather;
            put(&mut mesh, pos, false);
        }
        for (k, pair) in edge.windows(2).enumerate() {
            quad(&mut mesh, pair[0].0, pair[1].0, first + k as u32, first + k as u32 + 1);
        }
    }
    mesh
}

/// Büyük görselin arkasında duran yumuşak ışık.
fn light(ui: &Ui, rect: Rect, c: Color32) {
    let id = Id::new("buton3d-isik");
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let n = 128usize;
        let mut px = Vec::with_capacity(n * n * 4);
        for i in 0..n * n {
            let (x, y) = ((i % n) as f32 - 63.5, (i / n) as f32 - 63.5);
            let r = x.hypot(y) / 63.5;
            // Kenarda sıfıra inmesi için son dilim ayrıca söndürülür.
            let a = crate::halo_strength(r * 420.0) * (1.0 - ((r - 0.8) / 0.2).clamp(0.0, 1.0));
            px.extend([255, 255, 255, (a * 255.0).round() as u8]);
        }
        let img = egui::ColorImage::from_rgba_unmultiplied([n, n], &px);
        let t = ui.ctx().load_texture("isik", img, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let extra = ((rect.size() - vec2(super::PAGE[0], super::PAGE[1])) / 2.0).max(Vec2::ZERO);
    let at = Rect::from_center_size(rect.min + extra + vec2(490.0, 344.0), Vec2::splat(840.0));
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    ui.painter().with_clip_rect(rect).image(tex.id(), at, uv, c);
}

/// Dolan küçük pasta: süren bir işin ne kadarının bittiği.
fn pie(ui: &Ui, mid: Pos2, r: f32, share: f32) {
    let paint = ui.painter();
    paint.circle(mid, r, Color32::from_black_alpha(90), egui::Stroke::new(1.0_f32, faint(90)));
    // Başlarken de bir dilimi görünsün.
    let share = share.clamp(0.04, 1.0);
    let n = (share * 40.0).ceil() as u32;
    let mut m = Mesh::default();
    m.colored_vertex(mid, faint(235));
    for i in 0..=n {
        let turn = (i as f32 / n as f32 * share - 0.25) * std::f32::consts::TAU;
        m.colored_vertex(mid + Vec2::angled(turn) * (r - 0.5), faint(235));
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    paint.add(Shape::mesh(m));
}

/// Halkanın içinde kenarları yumuşak bir ışık: bakılmayı bekleyen sonuç.
fn lamp(ui: &Ui, mid: Pos2, r: f32, color: Color32) {
    const TURNS: u32 = 32;
    let paint = ui.painter();
    paint.circle(mid, r, faint(38), egui::Stroke::new(1.0_f32, faint(60)));
    let mut m = Mesh::default();
    m.colored_vertex(mid, color);
    // Ortası dolu, kenarına doğru sönen iki halka.
    let rings = [(0.44, color.gamma_multiply(0.94)), (0.76, Color32::TRANSPARENT)];
    for (share, c) in rings {
        for i in 0..TURNS {
            m.colored_vertex(mid + Vec2::angled(i as f32 / TURNS as f32 * std::f32::consts::TAU) * r * share, c);
        }
    }
    for i in 0..TURNS {
        let (a, b) = (1 + i, 1 + (i + 1) % TURNS);
        m.add_triangle(0, a, b);
        m.add_triangle(a, a + TURNS, b);
        m.add_triangle(b, a + TURNS, b + TURNS);
    }
    paint.add(Shape::mesh(m));
}

/// Fareyi izleyen balonun içindekiler.
#[derive(Default)]
pub(super) struct Balloon<'a> {
    pub title: &'a str,
    /// Sarı satır: neden kalması gerektiği.
    pub why: &'a str,
    /// Aralarına çizgi çekilerek yan yana yazılanlar.
    pub facts: Vec<String>,
    /// En alttaki satır.
    pub last: &'a str,
}

/// Oku farenin yanında duran balon. `area` penceredir; sağa sığmazsa sola geçer.
pub(super) fn balloon(p: &Pen, at: Pos2, area: Rect, say: &Balloon) {
    const PAD: Vec2 = vec2(14.0, 11.0);
    const ARROW: Vec2 = vec2(10.0, 9.0);
    const MOST: f32 = 300.0;
    const BAR: f32 = 15.0;
    let paint = p.ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("balon")));
    let text = |s: &str, font: FontId, c: Color32| paint.layout(s.to_owned(), font, c, MOST);
    // Satırlar; her satırda yan yana duranlar.
    let mut lines = vec![vec![text(say.title, p.st.b(14.5), WHITE)]];
    if !say.why.is_empty() {
        lines.push(vec![text(say.why, p.st.r(13.5), Color32::from_rgb(250, 208, 82))]);
    }
    lines.push(say.facts.iter().map(|s| text(s, p.st.r(13.5), faint(205))).collect());
    if !say.last.is_empty() {
        lines.push(vec![text(say.last, p.st.r(13.5), faint(205))]);
    }
    let wide = |line: &Vec<std::sync::Arc<egui::Galley>>| line.iter().map(|g| g.size().x).sum::<f32>() + BAR * line.len().saturating_sub(1) as f32;
    let tall = |line: &Vec<std::sync::Arc<egui::Galley>>| line.iter().map(|g| g.size().y).fold(0.0, f32::max) + 3.0;
    let size = vec2(lines.iter().map(wide).fold(0.0, f32::max), lines.iter().map(tall).sum::<f32>() - 3.0) + PAD * 2.0;

    let right = at.x + 14.0 + ARROW.x + size.x <= area.right() - 6.0;
    let side = if right { 1.0 } else { -1.0 };
    let tip = pos2(at.x + 14.0 * side, at.y);
    let left = if right { tip.x + ARROW.x } else { tip.x - ARROW.x - size.x };
    let top = (tip.y - size.y / 2.0).clamp(area.top() + 6.0, (area.bottom() - 6.0 - size.y).max(area.top() + 6.0));
    let r = Rect::from_min_size(pos2(left, top), size);
    let tip = pos2(tip.x, tip.y.clamp(r.top() + 22.0, r.bottom() - 22.0));

    let fill = color(crate::theme::mix(p.theme.pair[0], [1.0; 3], 0.08));
    let round = egui::CornerRadius::same(14);
    paint.add(egui::Shadow { offset: [0, 5], blur: 18, spread: 0, color: Color32::from_black_alpha(110) }.as_shape(r, round));
    paint.rect_filled(r, round, fill);
    let root = if right { r.left() } else { r.right() };
    let arrow = [pos2(root, tip.y - ARROW.y), tip, pos2(root, tip.y + ARROW.y)];
    paint.add(Shape::convex_polygon(arrow.to_vec(), fill, egui::Stroke::NONE));
    paint.add(Shape::closed_line(around(r, 14.0, arrow, right), egui::Stroke::new(1.0_f32, faint(96))));
    let mut y = r.top() + PAD.y;
    for line in &lines {
        let mut x = r.left() + PAD.x;
        for (i, g) in line.iter().enumerate() {
            if i > 0 {
                paint.rect_filled(Rect::from_min_size(pos2(x - BAR / 2.0, y + 2.0), vec2(1.0, g.size().y - 4.0)), 0.0, faint(110));
            }
            paint.galley(pos2(x, y), g.clone(), WHITE);
            x += g.size().x + BAR;
        }
        y += tall(line);
    }
}

/// Okuyla birlikte balonun çevresi.
fn around(r: Rect, round: f32, arrow: [Pos2; 3], left: bool) -> Vec<Pos2> {
    let mut line = Vec::new();
    // Sol üstten başlayıp sağa döner.
    let corners = [
        (r.left_top(), vec2(1.0, 1.0), 0.5),
        (r.right_top(), vec2(-1.0, 1.0), 0.75),
        (r.right_bottom(), vec2(-1.0, -1.0), 0.0),
        (r.left_bottom(), vec2(1.0, -1.0), 0.25),
    ];
    for (i, (corner, inside, turn)) in corners.into_iter().enumerate() {
        let mid = corner + inside * round;
        line.extend((0..=8).map(|k| mid + Vec2::angled((turn + k as f32 / 32.0) * std::f32::consts::TAU) * round));
        match i {
            1 if !left => line.extend(arrow),
            3 if left => line.extend(arrow.into_iter().rev()),
            _ => {}
        }
    }
    line
}

/// Sol menünün bir satırı.
pub struct Entry<'a> {
    pub theme: Theme,
    pub name: &'a str,
    /// "Yeni" etiketi.
    pub new: bool,
    pub sign: Sign,
}

/// Menü satırının köşesindeki işaret.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sign {
    #[default]
    None,
    /// Orada süren iş ne kadar ilerledi.
    Busy(f32),
    /// Tarama bitti, sonuçları bakılmayı bekliyor.
    Found,
    /// Bulunanların arasında tehlikeli bir şey var.
    Alarm,
}

/// Sol menü. `tail`: alta yaslanan satır sayısı. `slim` 1 ise yalnızca simgeler kalır ([`super::SLIM`] genişliğinde).
/// Tıklanan satırı döndürür.
pub fn sidebar(ui: &mut Ui, area: Rect, st: &Style, rows: &[Entry], picked: usize, tail: usize, slim: f32) -> Option<usize> {
    let slide = |wide: f32, narrow: f32| wide + (narrow - wide) * slim;
    let mut hit = None;
    let head = rows.len().saturating_sub(tail);
    for (i, Entry { theme, name, new, sign }) in rows.iter().enumerate() {
        let y = if i < head { 67.0 + i as f32 * 60.0 } else { area.height() - 130.5 + (i - head) as f32 * 60.0 };
        let r = Rect::from_min_size(area.min + vec2(slide(16.0, 14.0), y), vec2((slide(220.0, 52.0) / 4.0).round() * 4.0, 50.0));
        let b = SidebarButton::new(theme, name, i == picked).font(st.m(14.0)).size(r.size()).slim(slim);
        if ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(("menu", i)), |ui| ui.add(b)).inner.clicked() {
            hit = Some(i);
        }
        let corner = area.min + vec2(slide(214.0, 56.0), y + slide(25.0, 6.0));
        match sign {
            Sign::None => {}
            Sign::Busy(share) => pie(ui, corner, 9.5, *share),
            Sign::Found => lamp(ui, corner, 9.5, WHITE),
            Sign::Alarm => lamp(ui, corner, 9.5, Color32::from_rgb(246, 200, 72)),
        }
        if *new && slim > 0.5 {
            ui.painter().circle_filled(area.min + vec2(23.0, y + 11.0), 4.0, Color32::from_rgb(204, 84, 200));
        } else if *new {
            Pen::new(ui, area.min, st, *theme).tag(21.0, y + 5.0, st.words.new);
        }
    }
    let x = area.left() + slide(super::SIDEBAR, super::SLIM);
    let (a, b) = (area.top() + 110.0, area.bottom() - 220.0);
    let mid = (a + b) / 2.0;
    // Uçları solan ayırıcı çizgi.
    let mut m = Mesh::default();
    for (y, c) in [(a, 0u8), (mid, 34), (b, 0)] {
        m.colored_vertex(pos2(x, y), faint(c));
        m.colored_vertex(pos2(x + 1.0, y), faint(c));
    }
    for n in [0u32, 2] {
        m.add_triangle(n, n + 1, n + 2);
        m.add_triangle(n + 1, n + 3, n + 2);
    }
    ui.painter().add(Shape::mesh(m));
    hit
}

/// Açılır penceredeki satır.
pub struct Row<'a> {
    pub theme: Theme,
    pub icon: Icon,
    pub title: &'a str,
    pub note: &'a str,
}

/// Zil düğmesinin altında açılan öneri listesi. Tıklanan satır; boşluğa
/// tıklanırsa ya da Esc'ye basılırsa `Some(None)`.
pub fn popover(ui: &mut Ui, area: Rect, right_top: Pos2, st: &Style, theme: &Theme, title: &str, rows: &[Row]) -> Option<Option<usize>> {
    let away = ui.interact(area, ui.id().with("onerilerdisi"), Sense::click_and_drag()).clicked();
    let h = 58.0 + rows.len() as f32 * 66.0;
    let o = right_top - vec2(340.0, 0.0);
    let p = Pen::new(ui, o, st, *theme);
    let r = p.rect(0.0, 0.0, 340.0, h);
    p.ui.interact(r, p.ui.id().with("oneriler"), Sense::click_and_drag());
    panel(p.ui, r, 18.0, mixed(theme, 0.6, 1.0), mixed(theme, 0.34, 1.0), 80);
    p.text(20.0, 28.0, Align2::LEFT_CENTER, title, st.b(16.0), WHITE);
    let mut hit = None;
    for (i, row) in rows.iter().enumerate() {
        let y = 50.0 + i as f32 * 66.0;
        let r = p.rect(8.0, y, 324.0, 60.0);
        let resp: Response = p.ui.interact(r, p.ui.id().with(("oneri", i)), Sense::click());
        info(&resp, true, row.title);
        let look = fade(p.ui, &resp);
        p.panel(r, 12.0, 14 + (look.hover * 22.0) as u8, 10 + (look.hover * 18.0) as u8, 0);
        p.badge(36.0, y + 30.0, 32.0, &row.theme, row.icon);
        p.line(64.0, y + 20.0, 256.0, row.title, st.m(14.0), WHITE);
        p.line(64.0, y + 40.0, 256.0, row.note, st.r(13.0), faint(170));
        focus_ring(p.ui, &resp, r, 12.0);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            hit = Some(Some(i));
        }
    }
    let esc = p.ui.input(|i| i.key_pressed(egui::Key::Escape));
    hit.or((away || esc).then_some(None))
}
