//! The open apps under the question before a cleanup. Those that quit leave the list by themselves.

use crate::{Icons, Page};
use buton3d::pages::{Opener, Quitting};
use cleancraft_engine::OpenApp;
use std::time::{Duration, Instant};

/// How long an app may take to quit before the list says that it is still there. It may be asking something.
const PATIENCE: Duration = Duration::from_secs(8);
/// How often to look who is gone.
const PULSE: Duration = Duration::from_millis(300);

pub(crate) struct Crowd {
    pub(crate) page: Page,
    /// Each app, and when it was asked to quit.
    apps: Vec<(OpenApp, Option<Instant>)>,
    looked: Instant,
}

impl Crowd {
    /// `None` when nobody is in the way.
    pub(crate) fn new(page: Page, apps: Vec<OpenApp>, now: Instant) -> Option<Self> {
        (!apps.is_empty()).then(|| Self { page, apps: apps.into_iter().map(|a| (a, None)).collect(), looked: now })
    }

    /// Marks one app or all of them as asked; returns the process numbers of those to ask.
    pub(crate) fn ask(&mut self, nth: Option<usize>, now: Instant) -> Vec<i32> {
        let chosen = self.apps.iter_mut().enumerate().filter(|(i, _)| nth.is_none_or(|n| n == *i));
        chosen
            .map(|(_, (app, asked))| {
                *asked = Some(now);
                app.process
            })
            .collect()
    }

    /// Takes out who has quit.
    pub(crate) fn look(&mut self, now: Instant, is_open: impl Fn(&OpenApp) -> bool) {
        if now.duration_since(self.looked) >= PULSE {
            self.looked = now;
            self.apps.retain(|(app, _)| is_open(app));
        }
    }

    pub(crate) fn rows(&self, ctx: &egui::Context, icons: &mut Icons, now: Instant) -> Vec<Opener> {
        let state = |asked: &Option<Instant>| match asked {
            None => Quitting::Open,
            Some(at) if now.duration_since(*at) < PATIENCE => Quitting::Asked,
            Some(_) => Quitting::Stays,
        };
        self.apps
            .iter()
            .map(|(app, asked)| Opener { name: app.name.clone(), image: icons.of(ctx, &app.path, cleancraft_engine::ICON_SIDE).0, state: state(asked) })
            .collect()
    }

    pub(crate) fn pulse() -> Duration {
        PULSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_leave_the_list_when_they_quit() {
        let app = |process| OpenApp { process, name: format!("App {process}"), id: String::new(), path: format!("/none/{process}.app").into() };
        let now = Instant::now();
        assert!(Crowd::new(Page::Cleanup, Vec::new(), now).is_none());
        let mut crowd = Crowd::new(Page::Cleanup, vec![app(1), app(2), app(3)], now).unwrap();
        assert_eq!(crowd.ask(Some(1), now), [2]);
        let (ctx, mut icons) = (egui::Context::default(), Icons::default());
        let mut rows = |crowd: &Crowd, at| crowd.rows(&ctx, &mut icons, at).into_iter().map(|r| (r.name, r.state)).collect::<Vec<_>>();
        let row = |n: i32, state| (format!("App {n}"), state);
        assert_eq!(rows(&crowd, now), [row(1, Quitting::Open), row(2, Quitting::Asked), row(3, Quitting::Open)]);
        assert_eq!(rows(&crowd, now + PATIENCE)[1], row(2, Quitting::Stays));
        crowd.look(now + PULSE, |app| app.process != 2);
        assert_eq!(rows(&crowd, now), [row(1, Quitting::Open), row(3, Quitting::Open)]);
        assert_eq!(crowd.ask(None, now), [1, 3]);
    }
}
