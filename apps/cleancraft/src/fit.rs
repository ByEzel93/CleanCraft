//! Small screens. The page is made for a window of one size; where that doesn't fit, everything is drawn smaller instead
//! of being cut off.
use egui::{Context, Vec2, ViewportCommand};

/// What the bars at the edges of a screen and the title of the window need, in points.
const BARS: f32 = 80.0;
/// Below this nobody can read the texts any more.
const SMALLEST: f32 = 0.6;

/// How large a window can be drawn on a screen, at most as large as it was made.
fn zoom(window: Vec2, screen: Vec2) -> f32 {
    (screen.x / window.x).min((screen.y - BARS) / window.y).clamp(SMALLEST, 1.0)
}

pub struct Fit {
    window: Vec2,
    /// The screen it was fitted to. Somebody may zoom afterwards, and may move the window to another screen.
    screen: Option<Vec2>,
    /// The new zoom counts from the next frame on, and so does the size.
    waits: bool,
}

impl Fit {
    pub fn new(window: Vec2) -> Self {
        Self { window, screen: None, waits: false }
    }

    /// Call it with every frame.
    pub fn keep(&mut self, ctx: &Context) {
        if std::mem::take(&mut self.waits) {
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(self.window));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.window));
        }
        let now = ctx.zoom_factor();
        let screen = ctx.input(|i| i.viewport().monitor_size).map(|size| (size * now).round());
        if screen.is_none_or(|s| s.min_elem() <= 0.0) || screen == self.screen {
            return;
        }
        let before = self.screen.map_or(1.0, |s| zoom(self.window, s));
        self.screen = screen;
        let fitting = screen.map_or(1.0, |s| zoom(self.window, s));
        if (fitting - before).abs() > 0.005 {
            ctx.set_zoom_factor(fitting);
            self.waits = true;
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn a_window_is_never_larger_than_its_screen() {
        let window = vec2(1200.0, 720.0);
        for large in [vec2(1280.0, 800.0), vec2(1440.0, 900.0), vec2(3840.0, 2160.0)] {
            assert_eq!(zoom(window, large), 1.0);
        }
        // A laptop at 150 %, an old one, and the screen of GitHub's Windows.
        for small in [vec2(1280.0, 720.0), vec2(1366.0, 768.0), vec2(1024.0, 768.0)] {
            let drawn = window * zoom(window, small);
            assert!(drawn.x <= small.x + 0.01 && drawn.y + BARS <= small.y + 0.01 && zoom(window, small) > 0.8, "{small}: {drawn}");
        }
        assert_eq!(zoom(window, vec2(300.0, 200.0)), SMALLEST);
    }
}
