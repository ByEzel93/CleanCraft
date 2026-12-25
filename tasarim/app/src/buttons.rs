//! Buton sayfası: her rengin butonları ve bütün halleri.

use crate::theme::color;
use crate::{at, export, font, H, W};
use buton3d::widgets::{GlassButton, PillButton, RoundButton, SidebarButton, TileButton};
use buton3d::{to_hex, Icon, Theme};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Ui};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const SCAN_SECONDS: f64 = 6.0;

#[derive(Default)]
pub struct Buttons {
    picked: usize,
    scan_from: Option<f64>,
    disabled: bool,
    note: Option<(String, f64)>,
    saving: Option<Receiver<Result<(usize, PathBuf), String>>>,
}

impl Buttons {
    fn say(&mut self, ui: &Ui, text: impl Into<String>) {
        self.note = Some((text.into(), ui.input(|i| i.time) + 4.0));
    }

    fn progress(&mut self, ui: &Ui) -> Option<f32> {
        let from = self.scan_from?;
        let p = (ui.input(|i| i.time) - from) / SCAN_SECONDS;
        if p >= 1.15 {
            self.scan_from = None;
            return None;
        }
        ui.ctx().request_repaint();
        Some(p.min(1.0) as f32)
    }
}

/// Seçili butonun, projeye yapıştırılmaya hazır kodu.
fn snippet(i: usize) -> String {
    let id = ["VIOLET", "GREEN", "MAGENTA", "ORANGE", "BLUE", "TEAL", "INDIGO", "SKY", "PLUM"][i];
    format!(
        "use buton3d::{{widgets::RoundButton, Theme}};\n\nif ui.add(RoundButton::new(&Theme::{id}, \"Tara\")).clicked() {{\n    // tıklanınca olacaklar\n}}\n"
    )
}

impl Buttons {
    /// Sayfalara dönülecekse `true`.
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let area = ui.max_rect();
        buton3d::pages::backdrop(ui, area, &Theme::ALL[self.picked]);
        let o = area.min;
        // Pencere büyüyünce sağ sütun ve alt şerit ortada kalsın.
        let (dx, dy) = (((area.width() - W) / 2.0).max(0.0), ((area.height() - H) / 2.0).max(0.0));
        let theme = Theme::ALL[self.picked];
        let white = Color32::WHITE;
        let faint = Color32::from_white_alpha(165);

        // Büyük canlı buton.
        let p = self.progress(ui);
        let d = 200.0;
        let hero = Rect::from_center_size(o + vec2(490.0 + dx, 312.0 + dy), vec2(d, d));
        let label = if p.is_some() { "Durdur" } else { "Tara" };
        let big = RoundButton::new(&theme, label).diameter(d).progress(p).enabled(!self.disabled);
        if at(ui, "hero", hero, big).clicked() {
            self.scan_from = if p.is_some() { None } else { Some(ui.input(|i| i.time)) };
        }

        // Sol menü.
        for (i, t) in Theme::ALL.iter().enumerate() {
            let r = Rect::from_min_size(o + vec2(16.0, 67.0 + i as f32 * 60.0), vec2(220.0, 50.0));
            if at(ui, ("menu", i), r, SidebarButton::new(t, t.name, i == self.picked).font(font("medium", 14.0))).clicked() {
                self.picked = i;
                self.scan_from = None;
            }
        }
        let x = o.x + 251.0;
        ui.painter().line_segment([pos2(x, o.y + 110.0), pos2(x, o.y + 600.0)], egui::Stroke::new(1.0, Color32::from_white_alpha(18)));

        // Sağ üst.
        let save = PillButton::new("Hepsini PNG Kaydet").font(font("medium", 14.0));
        let pr = Rect::from_min_size(pos2(area.right() - 176.0, o.y + 8.0), vec2(168.0, 40.0));
        if at(ui, "png", pr, save).clicked() && self.saving.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(export::to_downloads());
                ctx.request_repaint();
            });
            self.saving = Some(rx);
            self.say(ui, "Resimler kaydediliyor…");
        }
        let gr = Rect::from_min_size(pos2(area.right() - 220.0, o.y + 12.0), vec2(32.0, 32.0));
        if at(ui, "bell", gr, GlassButton::new(Icon::Bell, "Cam buton örneği")).clicked() {
            self.say(ui, "Cam buton çalışıyor.");
        }

        let br = Rect::from_min_size(o + vec2(272.0, 18.0), vec2(34.0, 34.0));
        let leave = at(ui, "don", br, GlassButton::new(Icon::Back, "Sayfalara dön")).clicked();

        // Sağ sütun: ad, renkler, işlemler.
        let c = o + vec2(728.0 + dx, dy);
        ui.painter().text(pos2(c.x, c.y + 218.0), Align2::LEFT_CENTER, theme.name, font("light", 42.0), white);
        ui.painter().text(pos2(c.x, c.y + 272.0), Align2::LEFT_CENTER, "Üstüne gel, bas, tıkla: buton canlı.", font("regular", 17.0), faint);

        let actions = [
            (if self.scan_from.is_some() { Icon::Stop } else { Icon::Play }, if self.scan_from.is_some() { "Durdur" } else { "İlerlemeyi Göster" }),
            (Icon::Code, "Rust Kodunu Kopyala"),
            (Icon::Shield, if self.disabled { "Butonu Aç" } else { "Butonu Kapat" }),
        ];
        for (i, (icon, text)) in actions.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(c.x, c.y + 322.0 + i as f32 * 52.0), vec2(320.0, 28.0));
            if at(ui, ("is", i), r, TileButton::new(&theme, icon, text).font(font("semibold", 16.0))).clicked() {
                match i {
                    0 => {
                        self.disabled = false;
                        self.scan_from = if self.scan_from.is_some() { None } else { Some(ui.input(|i| i.time)) };
                    }
                    1 => {
                        ui.ctx().copy_text(snippet(self.picked));
                        self.say(ui, "Kod kopyalandı, projene yapıştırabilirsin.");
                    }
                    _ => {
                        self.disabled = !self.disabled;
                        self.scan_from = None;
                    }
                }
            }
        }

        // Alt şerit: butonun beş hali yan yana.
        let states: [(&str, Option<f32>, bool, (f32, f32)); 5] = [
            ("Normal", None, false, (0.0, 0.0)),
            ("Üstünde", None, false, (1.0, 0.0)),
            ("Basılı", None, false, (0.0, 1.0)),
            ("Çalışıyor", Some(0.65), false, (0.0, 0.0)),
            ("Kapalı", None, true, (0.0, 0.0)),
        ];
        for (i, (name, prog, off, pose)) in states.into_iter().enumerate() {
            let m = o + vec2(330.0 + dx + i as f32 * 120.0, 590.0 + dy * 2.0);
            let b = RoundButton::new(&theme, "Tara").diameter(76.0).glow(false).progress(prog).enabled(!off).pose(pose.0, pose.1);
            at(ui, ("hal", i), Rect::from_center_size(m, vec2(76.0, 76.0)), b);
            ui.painter().text(m + vec2(0.0, 62.0), Align2::CENTER_CENTER, name, font("regular", 13.0), faint);
        }

        // Renk kodları.
        for (i, (name, v)) in [("Gövde", theme.tint), ("Halka", theme.ring), ("Vurgu", theme.accent)].into_iter().enumerate() {
            let r = Rect::from_min_size(o + vec2(962.0 + dx, 553.0 + dy * 2.0 + i as f32 * 28.0), vec2(200.0, 24.0));
            let resp = ui.interact(r, ui.scope_id().with(("renk", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name} rengini kopyala")));
            let ink = if resp.hovered() { white } else { faint };
            ui.painter().circle(pos2(r.left() + 9.0, r.center().y), 8.0, color(v), egui::Stroke::new(1.0, Color32::from_white_alpha(90)));
            ui.painter().text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, name, font("regular", 13.0), ink);
            ui.painter().text(pos2(r.left() + 84.0, r.center().y), Align2::LEFT_CENTER, to_hex(v), font("medium", 13.0), white);
            if resp.clicked() {
                ui.ctx().copy_text(to_hex(v));
                self.say(ui, format!("{} kopyalandı.", to_hex(v)));
            }
        }

        if let Some(done) = self.saving.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.saving = None;
            match done {
                Ok((n, _)) => self.say(ui, format!("{n} resim İndirilenler'deki 3d-butonlar klasörüne kaydedildi.")),
                Err(e) => self.say(ui, format!("Kaydedilemedi: {e}")),
            }
        }
        if let Some((text, until)) = &self.note {
            let now = ui.input(|i| i.time);
            if now < *until {
                ui.painter().text(pos2(area.right() - 24.0, area.bottom() - 24.0), Align2::RIGHT_CENTER, text, font("medium", 13.0), white);
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(until - now));
            } else {
                self.note = None;
            }
        }
        leave
    }
}
