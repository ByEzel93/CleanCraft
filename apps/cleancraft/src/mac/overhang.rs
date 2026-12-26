//! Lets the round button hang over the window's bottom edge. A window can't draw outside itself, and macOS
//! traces its shadow and a thin line around everything drawn in it. So the button has a clear window of its
//! own, without a shadow, attached to the main one: macOS then moves, hides and minimises both together.
use buton3d::pages::{Face, Place, ROUND};
use buton3d::widgets::RoundButton;
/// How much clear room a picture of the window has below the page, where the button hangs.
pub use cleancraft_ui_egui::OVERHANG as BAND;
use egui::{Color32, Context, FontId, Rect, Stroke, UiBuilder, ViewportBuilder, ViewportId, vec2};
use egui_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSEvent, NSView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask};
use objc2_foundation::NSPoint;

/// The button's light needs more room than the button.
const SIDE: f32 = 256.0;
const TITLE: &str = "CleanCraft button";

/// Where the button goes in this frame; ask before drawing the page. Full screen has no edge to hang over.
pub fn place(frame: &eframe::Frame) -> Place {
    match main_window(frame) {
        Some(w) if !w.styleMask().contains(NSWindowStyleMask::FullScreen) => Place::Detached,
        _ => Place::Inside,
    }
}

fn main_window(frame: &eframe::Frame) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = frame.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: the handle is borrowed from the live window, and egui draws on the main thread, where its view belongs.
    unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()
}

fn button_window() -> Option<Retained<NSWindow>> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    app.windows().iter().find(|w| w.title().to_string() == TITLE)
}

#[derive(Default)]
pub struct Overhang {
    open: bool,
}

impl Overhang {
    /// Draws the button; true when it was pressed. Call it after the page. Without a `face` the window stays, empty
    /// and open to clicks on what is behind it.
    pub fn show(&mut self, ctx: &Context, frame: &eframe::Frame, face: Option<&Face>, font: &FontId) -> bool {
        let Some(main) = main_window(frame) else { return false };
        if !self.open {
            if face.is_none() {
                return false;
            }
            if !main.isVisible() {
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
            let Some(own) = button_window() else { return false };
            let over = face.is_some_and(|f| attach(&main, &own, f, zoom));
            let held = NSEvent::pressedMouseButtons() & 1 != 0;
            let pressing = held && ui.input(|i| i.pointer.any_down());
            // Only the disc takes clicks; those on the light around it go to what is behind.
            own.setIgnoresMouseEvents(!(over || pressing));
            if own.isKeyWindow() && !held {
                // The keyboard stays with the main window.
                main.makeKeyWindow();
            }
            let Some(face) = face else { return false };
            let middle = ui.max_rect().center();
            let mut button = RoundButton::new(&face.theme, &face.label).diameter(ROUND).font(font.clone()).progress(face.progress).enabled(face.enabled);
            if !over {
                // A window that ignores the mouse isn't told that the pointer left.
                button = button.pose(0.0, 0.0);
            }
            if face.focused {
                ui.painter().circle_stroke(middle, ROUND / 2.0 + 3.0, Stroke::new(1.5, Color32::from_white_alpha(150)));
            }
            let disc = Rect::from_center_size(middle, vec2(ROUND, ROUND));
            ui.scope_builder(UiBuilder::new().max_rect(disc).id_salt("overhang"), |ui| ui.add(button)).inner.clicked()
        })
    }
}

/// Ties the button's window to the main one and puts it in place. True while the pointer is on the button.
fn attach(main: &NSWindow, own: &NSWindow, face: &Face, zoom: f32) -> bool {
    // On a Mac the screen starts at the bottom left.
    let area = main.contentRectForFrameRect(main.frame());
    let x = area.origin.x + f64::from(face.center.x * zoom);
    let y = area.origin.y + area.size.height - f64::from(face.center.y * zoom);
    let (at, size) = (own.frame().origin, own.frame().size);
    let to = NSPoint::new(x - size.width / 2.0, y - size.height / 2.0);
    if (at.x - to.x).abs() > 0.4 || (at.y - to.y).abs() > 0.4 {
        own.setFrameOrigin(to);
    }
    if own.parentWindow().is_none() && main.isVisible() {
        own.setExcludedFromWindowsMenu(true);
        // SAFETY: both windows are alive and different, and the main one is not a child of the other, so there is no loop.
        unsafe { main.addChildWindow_ordered(own, NSWindowOrderingMode::Above) };
    }
    let mouse = NSEvent::mouseLocation();
    face.enabled && (mouse.x - x).hypot(mouse.y - y) <= f64::from(ROUND * zoom / 2.0)
}
