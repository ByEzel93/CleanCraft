//! Yuvarlak düğmeyi pencerenin alt kenarından taşırır: yarısı içeride, yarısı
//! dışarıda. Bir pencere kendi dışına çizemediği için düğme, ana pencereye
//! bağlı ikinci bir saydam pencerede durur ve onunla birlikte taşınır.
//!
//! Yalnızca Mac'te çalışır. Başka sistemde ya da tam ekranda `place`
//! `Place::Inside` döner ve düğme pencerenin içinde çizilir.

use buton3d::pages::{Face, Place};
use eframe::egui::{Context, FontId};

#[derive(Default)]
pub struct Overhang {
    #[cfg(target_os = "macos")]
    open: bool,
}

#[cfg(not(target_os = "macos"))]
impl Overhang {
    pub fn place(&self, _frame: &eframe::Frame) -> Place {
        Place::Inside
    }

    pub fn show(&mut self, _ctx: &Context, _frame: &eframe::Frame, _face: Option<&Face>, _font: FontId) -> bool {
        false
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use buton3d::pages::ROUND;
    use buton3d::widgets::RoundButton;
    use eframe::egui::{self, vec2, Rect, UiBuilder, ViewportBuilder, ViewportId};
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEvent, NSView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask};
    use objc2_foundation::NSPoint;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// Işığın sığması için pencere düğmeden büyüktür.
    const SIDE: f32 = 256.0;
    const TITLE: &str = "buton3d taşan düğme";

    fn parent(frame: &eframe::Frame) -> Option<Retained<NSWindow>> {
        let RawWindowHandle::AppKit(h) = frame.window_handle().ok()?.as_raw() else { return None };
        // Güvenli: görünüm, pencere yaşadığı sürece geçerlidir ve ana iş parçacığındayız.
        unsafe { h.ns_view.cast::<NSView>().as_ref() }.window()
    }

    fn child() -> Option<Retained<NSWindow>> {
        let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
        app.windows().iter().find(|w| w.title().to_string() == TITLE)
    }

    impl Overhang {
        /// Düğmenin bu karede nerede duracağı; sayfadan önce sorulur.
        pub fn place(&self, frame: &eframe::Frame) -> Place {
            match parent(frame) {
                Some(w) if !w.styleMask().contains(NSWindowStyleMask::FullScreen) => Place::Detached,
                _ => Place::Inside,
            }
        }

        /// Düğmeyi çizer; basıldıysa `true` döner. Sayfadan sonra çağrılır.
        /// `face` yoksa pencere açık kalır ama boş ve tıklamaya kapalıdır.
        pub fn show(&mut self, ctx: &Context, frame: &eframe::Frame, face: Option<&Face>, font: FontId) -> bool {
            let Some(parent) = parent(frame) else { return false };
            if !self.open {
                if face.is_none() {
                    return false;
                }
                if !parent.isVisible() {
                    // Ana pencere daha ekrana gelmedi.
                    ctx.request_repaint();
                    return false;
                }
                self.open = true;
            }
            let zoom = ctx.zoom_factor();
            let look = ViewportBuilder::default()
                .with_title(TITLE)
                .with_inner_size([SIDE, SIDE])
                .with_decorations(false)
                .with_transparent(true)
                .with_has_shadow(false)
                .with_resizable(false)
                .with_active(false);
            ctx.show_viewport_immediate(ViewportId::from_hash_of(TITLE), look, |ui, _| {
                let Some(child) = child() else { return false };
                let over = face.is_some_and(|f| attach(&parent, &child, f, zoom));
                let held = NSEvent::pressedMouseButtons() & 1 != 0;
                let ours = held && ui.input(|i| i.pointer.any_down());
                // Yalnızca yuvarlağın kendisi tıklanır; çevresindeki ışık alttakine bırakılır.
                child.setIgnoresMouseEvents(!(over || ours));
                if child.isKeyWindow() && !held {
                    // Klavye ana pencerede kalsın.
                    parent.makeKeyWindow();
                }
                let Some(f) = face else { return false };
                let c = ui.max_rect().center();
                let mut b = RoundButton::new(&f.theme, &f.label).diameter(ROUND).font(font.clone()).progress(f.progress).enabled(f.enabled);
                if !over {
                    // Fare çıkınca pencereye haber gelmez; üstünde kalmış gibi görünmesin.
                    b = b.pose(0.0, 0.0);
                }
                if f.focused {
                    ui.painter().circle_stroke(c, ROUND / 2.0 + 3.0, egui::Stroke::new(1.5_f32, egui::Color32::from_white_alpha(150)));
                }
                let r = Rect::from_center_size(c, vec2(ROUND, ROUND));
                ui.scope_builder(UiBuilder::new().max_rect(r).id_salt("tasan"), |ui| ui.add(b)).inner.clicked()
            })
        }
    }

    /// Pencereyi ana pencereye bağlar ve yerine koyar. Fare düğmenin
    /// üstündeyse `true` döner.
    fn attach(parent: &NSWindow, child: &NSWindow, face: &Face, zoom: f32) -> bool {
        // Mac'te ekranın başlangıcı sol alttır.
        let area = parent.contentRectForFrameRect(parent.frame());
        let x = area.origin.x + (face.center.x * zoom) as f64;
        let y = area.origin.y + area.size.height - (face.center.y * zoom) as f64;
        let size = child.frame().size;
        let to = NSPoint::new(x - size.width / 2.0, y - size.height / 2.0);
        let at = child.frame().origin;
        if (at.x - to.x).abs() > 0.4 || (at.y - to.y).abs() > 0.4 {
            child.setFrameOrigin(to);
        }
        if child.parentWindow().is_none() && parent.isVisible() {
            child.setExcludedFromWindowsMenu(true);
            // Bağlı pencere, ana pencere taşınınca kendiliğinden onunla gider.
            unsafe { parent.addChildWindow_ordered(child, NSWindowOrderingMode::Above) };
        }
        let m = NSEvent::mouseLocation();
        face.enabled && (m.x - x).hypot(m.y - y) <= (ROUND * zoom / 2.0) as f64
    }
}
