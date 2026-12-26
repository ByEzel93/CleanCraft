//! The words of the window that says what CleanCraft is, which version this is, and whether there is a newer one.
use crate::i18n::{fill, tr};
use crate::settings::news;
use buton3d::Icon;
use buton3d::pages::About;
use buton3d::pages::about::Press;
use cleancraft_engine::{Command, Renewal, Site, VERSION};
use egui::load::SizedTexture;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};

const SITES: [Site; 4] = [Site::Release, Site::Home, Site::Report, Site::Licence];

#[derive(Default)]
pub(crate) struct Window {
    pub open: bool,
    /// Somebody asked for it while it was open, so it comes to the front.
    pub called: bool,
    /// The app's icon, once it was shown.
    icon: Option<TextureHandle>,
}

fn icon(ctx: &Context) -> Option<TextureHandle> {
    let picture = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ctx.load_texture("app icon", ColorImage::from_rgba_unmultiplied(size, &picture), TextureOptions::LINEAR))
}

impl Window {
    pub fn call(&mut self) {
        (self.open, self.called) = (true, self.open);
    }

    pub fn words(&mut self, ctx: &Context, renewal: &Renewal) -> About {
        if self.icon.is_none() {
            self.icon = icon(ctx);
        }
        About { icon: self.icon.as_ref().map(SizedTexture::from_handle), ..words(renewal) }
    }
}

fn words(renewal: &Renewal) -> About {
    let news = news(renewal);
    let name = |site| match site {
        Site::Release => (Icon::Spark, tr("What's New")),
        Site::Home => (Icon::Code, tr("Source Code")),
        Site::Report => (Icon::Bug, tr("Report a Problem")),
        Site::Licence => (Icon::Paper, tr("Licence")),
    };
    About {
        icon: None,
        name: "CleanCraft".to_owned(),
        version: fill("Version {}", &[VERSION]),
        line: tr("See what takes up space, and clear it safely.").to_owned(),
        state: if *renewal == Renewal::Unknown { tr("Is there a newer version?").to_owned() } else { news.text },
        note: news.note.to_owned(),
        button: news.button.to_owned(),
        calls: matches!(renewal, Renewal::Ready(_)),
        links: SITES.map(name).map(|(icon, name)| (icon, name.to_owned())).to_vec(),
        foot: vec![tr("Free and open source, MIT or Apache-2.0").to_owned(), "© 2026 The CleanCraft contributors".to_owned()],
    }
}

/// What a press in the window does.
pub(crate) fn command(press: Press, renewal: &Renewal) -> Command {
    match press {
        Press::Button => news(renewal).deed,
        Press::Link(nth) => Command::Visit(SITES.get(nth).copied().unwrap_or(Site::Home)),
    }
}
