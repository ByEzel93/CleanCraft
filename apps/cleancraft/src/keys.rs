//! Keeps the keyboard to CleanCraft while the screen is wiped. macOS lets an app switch off its own shortcuts, as a
//! kiosk does, so nobody has to allow anything.
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationPresentationOptions as Options};

/// How macOS was set before, while the keys are locked.
#[derive(Default)]
pub struct Keys(Option<Options>);

/// `now` with everything switched off that leads out of the app. These go together only with a Dock and a menu bar
/// that are hidden, and each of the two may be hidden in one way only.
fn locked(now: Options) -> Options {
    let mut all = now | Options::DisableProcessSwitching | Options::DisableForceQuit | Options::DisableSessionTermination | Options::DisableHideApplication;
    if !now.contains(Options::HideDock) {
        all |= Options::AutoHideDock;
    }
    if !now.contains(Options::HideMenuBar) {
        all |= Options::AutoHideMenuBar;
    }
    all
}

impl Keys {
    pub fn lock(&mut self, wanted: bool) {
        let Some(main) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(main);
        let now = app.presentationOptions();
        if wanted {
            // Filling the screen sets its own, so this is looked at again with every frame.
            if locked(now) != now {
                app.setPresentationOptions(locked(now));
            }
            self.0.get_or_insert(now);
        } else if let Some(before) = self.0.take() {
            app.setPresentationOptions(before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_combinations_that_macos_takes_are_made() {
        for now in [Options::Default, Options::FullScreen | Options::AutoHideDock | Options::AutoHideMenuBar, Options::HideDock | Options::HideMenuBar] {
            let all = locked(now);
            assert!(all.contains(now) && all.contains(Options::DisableProcessSwitching));
            assert!(all.contains(Options::AutoHideDock) != all.contains(Options::HideDock));
            assert!(all.contains(Options::AutoHideMenuBar) != all.contains(Options::HideMenuBar));
            assert_eq!(locked(all), all);
        }
    }
}
