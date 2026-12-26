//! The window without what only macOS has. Everything here answers like its counterpart in `mac`.

/// The menus of the window are in the page itself.
pub mod bar {
    use cleancraft_ui_egui::menu::{Choice, Menu};

    pub struct Bar;

    impl Bar {
        pub fn new(_: egui::Context) -> Option<Self> {
            None
        }

        pub fn show(&mut self, _: Vec<Menu>) {}

        pub fn take(&self) -> Option<Choice> {
            None
        }
    }
}

pub mod folder {
    use std::path::PathBuf;

    /// Waits until a folder is chosen, or a file; `None` when the person changed their mind.
    pub fn choose([message, _]: [&str; 2], files: bool) -> Option<PathBuf> {
        let question = rfd::FileDialog::new().set_title(message);
        if files { question.pick_file() } else { question.pick_folder() }
    }
}

/// Only macOS lets an app keep the keyboard to itself.
pub mod keys {
    #[derive(Default)]
    pub struct Keys(());

    impl Keys {
        pub fn lock(&mut self, _: bool) {}
    }
}

pub mod look {
    use std::path::Path;

    /// Shows a file with the program for it.
    pub fn preview(path: &Path) {
        if let Err(e) = cleancraft_engine::open(path) {
            eprintln!("Couldn't open {}: {e}", path.display());
        }
    }

    pub fn chime() {}

    pub fn wants_calm() -> bool {
        false
    }

    /// Whether a window comes to the front is up to the desktop.
    pub fn stay_behind() -> Option<eframe::EventLoopBuilderHook> {
        None
    }

    pub fn accent() -> Option<[f32; 3]> {
        None
    }
}

/// There is no icon beside the clock yet, so closing the window ends CleanCraft.
pub mod menu {
    use cleancraft_engine::Speed;
    use cleancraft_ui_egui::menu::Choice;
    use std::path::PathBuf;

    pub struct MenuBar;

    impl MenuBar {
        pub fn new(_: PathBuf, _: egui::Context) -> Option<Self> {
            None
        }

        pub fn take(&self) -> Option<Choice> {
            None
        }

        pub fn offer(&self, _: Option<&str>) {}

        pub fn take_speed(&self) -> Option<Option<Speed>> {
            None
        }
    }

    pub fn hide() {}

    pub fn tend_dock(_: bool) {}

    pub fn show() {}
}

pub mod notify {
    pub struct Notices;

    impl Notices {
        pub fn new(_: egui::Context) -> Option<Self> {
            None
        }

        pub fn show(&mut self, _: &[String; 2]) -> usize {
            0
        }

        pub fn take_answer(&self) -> Option<usize> {
            None
        }
    }
}

/// The round button stays inside the window.
pub mod overhang {
    use buton3d::pages::{Face, Place};
    use egui::{Context, FontId};

    pub const BAND: f32 = 0.0;

    pub fn place(_: &eframe::Frame) -> Place {
        Place::Inside
    }

    #[derive(Default)]
    pub struct Overhang(());

    impl Overhang {
        pub fn show(&mut self, _: &Context, _: &eframe::Frame, _: Option<&Face>, _: &FontId) -> bool {
            false
        }
    }
}

pub mod shade {
    #[derive(Default)]
    pub struct Shade(());

    impl Shade {
        pub fn draw(&mut self, _: bool) {}
    }
}
