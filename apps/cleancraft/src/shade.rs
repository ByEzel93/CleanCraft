//! Turns the other screens black while one is wiped: people clean all of them in one go, and nothing on them may be
//! clicked by the cloth.
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSColor, NSScreen, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};

/// A black window for each screen but the one CleanCraft is on.
#[derive(Default)]
pub struct Shade(Vec<Retained<NSWindow>>);

impl Shade {
    /// Asked with every frame, because somebody may connect a screen meanwhile.
    pub fn draw(&mut self, wanted: bool) {
        if !wanted && self.0.is_empty() {
            return;
        }
        let Some(main) = MainThreadMarker::new() else { return };
        let own = NSApplication::sharedApplication(main).keyWindow().and_then(|w| w.screen());
        let others: Vec<_> = match own {
            Some(own) if wanted => NSScreen::screens(main).iter().filter(|s| s.frame() != own.frame()).collect(),
            // Without knowing which screen shows how to leave, none is covered.
            _ => Vec::new(),
        };
        let same = self.0.len() == others.len() && self.0.iter().zip(&others).all(|(w, s)| w.frame() == s.frame());
        if !same {
            self.0.drain(..).for_each(|w| w.close());
            self.0 = others.iter().map(|s| cover(s, main)).collect();
        }
    }
}

fn cover(screen: &NSScreen, main: MainThreadMarker) -> Retained<NSWindow> {
    let window = NSWindow::alloc(main);
    // SAFETY: a plain window on the main thread; it isn't released when it closes, so the one reference here stays good.
    let window = unsafe {
        let window =
            NSWindow::initWithContentRect_styleMask_backing_defer(window, screen.frame(), NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
        window.setReleasedWhenClosed(false);
        window
    };
    window.setBackgroundColor(Some(&NSColor::blackColor()));
    window.setLevel(NSScreenSaverWindowLevel);
    window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary);
    window.setExcludedFromWindowsMenu(true);
    window.orderFrontRegardless();
    window
}
