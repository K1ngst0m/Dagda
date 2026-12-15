//! UI is fitted inside the visible game rectangle in both window points
//! and drawable pixels. Save bars follow the two edges on narrow views.
use super::{H, W};
// Store the displayed transform, including its anchor, so the first pointer
// event after changing settings uses the exact inverse of the last picture.
#[derive(Clone, Copy, PartialEq)]
pub struct Fit {
    percent: u8,
    anchor: (f32, f32),
    swap_sheet: bool,
}
impl Default for Fit {
    fn default() -> Self {
        Self {
            percent: 100,
            anchor: (0.5, 0.5),
            swap_sheet: false,
        }
    }
}
impl Fit {
    pub fn for_view(view: crate::game::View, percent: u8) -> Self {
        use crate::game::Page;
        let anchor = match view.page {
            _ if view.swap_sheet => (0., 1.),
            Page::Battle if matches!(view.mode, 8 | 18 | 19) => (0., 0.),
            Page::Battle
                if view.choice.is_none()
                    && !view.horizontal_party
                    && !view.speakers
                    && view.mode != 6 =>
            {
                (0., 1.)
            }
            Page::Dialogue => (0.5, 1.),
            _ => (0.5, 0.5),
        };
        Self {
            percent,
            anchor,
            swap_sheet: view.swap_sheet,
        }
    }
    pub fn for_game(game: &crate::game::Game, percent: u8) -> Self {
        let mut fit = Self::for_view(game.view, percent);
        if game.view.page == crate::game::Page::Field {
            if let Some(map) = game.map.as_ref().filter(|map| !map.open) {
                fit.anchor = if map.scanning.is_some() {
                    (0., 0.)
                } else {
                    (1., 0.)
                };
            }
        }
        fit
    }

    // The party stays at the left. Slide the command rail independently so
    // that shrinking the HUD does not pull the commands away from the target.
    pub(super) fn command_offset(self, v: crate::game::View) -> i32 {
        if v.page != crate::game::Page::Battle
            || v.mode != 1
            || v.choice.is_some()
            || self.anchor.0 != 0.
        {
            return 0;
        }
        let (left, _, width, _) = crate::controls::geometry(v);
        let span = width * i32::from(v.count);
        (64000 / i32::from(self.percent) - span / 2 - left).clamp(0, (1254 - span - left).max(0))
    }

    pub(super) fn pointer(self, view: crate::game::View, (x, y): (f32, f32)) -> (f32, f32) {
        let shift = self.command_offset(view);
        if shift != 0 {
            let (_, top, _, h) = crate::controls::geometry(view);
            if (top as f32..(top + h) as f32).contains(&y) {
                return (x - shift as f32, y);
            }
        }
        (x, y)
    }
    pub fn layout(self, size: (u32, u32), aspect: f32, edges: bool) -> Layout {
        let (w, h) = size;
        let mut l = Layout::new((w, h), aspect, edges);
        let original = l.scale;
        l.scale *= f32::from(self.percent) / 100.;
        let dw = (original - l.scale) * W as f32;
        let dh = (original - l.scale) * H as f32;
        l.left += self.anchor.0 * dw;
        if self.swap_sheet {
            // Projected stat icons are measured up from the bottom of the game
            // rectangle. On a 16:10 panel that is 40px below the UI safe area.
            let height = (h as f32).min(w as f32 / aspect);
            l.top = (h as f32 + height) * 0.5 - H as f32 * l.scale;
            l.gap = 0.;
        } else if edges {
            l.gap += dh;
        } else {
            l.top += self.anchor.1 * dh;
        }
        l
    }
}

pub struct Layout {
    pub scale: f32,
    pub left: f32,
    pub top: f32,
    pub(crate) gap: f32,
}
impl Layout {
    pub fn new((w, h): (u32, u32), aspect: f32, edges: bool) -> Self {
        let (w, h) = (w as f32, h as f32);
        let game_h = h.min(w / aspect);
        let scale = (game_h / H as f32).min(game_h * aspect / W as f32);
        let gap = if edges {
            (game_h - H as f32 * scale).max(0.)
        } else {
            0.
        };
        Self {
            scale,
            left: (w - W as f32 * scale) / 2.,
            top: (h - H as f32 * scale - gap) / 2.,
            gap,
        }
    }
    pub fn bands(&self) -> impl Iterator<Item = (u32, u32, f32)> {
        let cut = if self.gap > 0.5 { H / 2 } else { H };
        [
            (0, cut, self.top),
            (cut, H - cut, self.top + cut as f32 * self.scale + self.gap),
        ]
        .into_iter()
        .filter(|&(_, height, _)| height > 0)
    }
    pub fn point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        self.bands().find_map(|(start, h, top)| {
            let local = (y - top) / self.scale;
            (local >= 0. && local < h as f32)
                .then_some(((x - self.left) / self.scale, local + start as f32))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_hits_follow_raised_tiles_and_shortcuts_clear_the_last_member() {
        use crate::{
            controls::{geometry, hit_test, Intent},
            game::{Page, View},
        };
        for count in 3..=8 {
            let view = View {
                page: Page::Battle,
                mode: 1,
                count,
                shortcuts: 0x227,
                ready: true,
                ..Default::default()
            };
            let (x, y, w, _) = geometry(view);
            for percent in (70..=100).step_by(5) {
                let fit = Fit::for_view(view, percent);
                let left = x + fit.command_offset(view);
                assert!(left >= 26 && left + i32::from(count) * w <= 1254);
                for i in 0..count {
                    let p = ((left + w * i32::from(i) + w / 2) as f32, (y + 40) as f32);
                    assert!(
                        matches!(hit_test(view,fit.pointer(view,p)),Some(Intent::Row(n)) if n==i)
                    );
                }
                assert!(hit_test(view, fit.pointer(view, (1150., 675.))).is_none());
                assert!(hit_test(view, fit.pointer(view, (60., 580.))).is_none());
                for roster in [(2, false), (3, true), (4, true)] {
                    let v = View {
                        battle_party: Some(roster),
                        ..view
                    };
                    for (x, top, key, _) in crate::actions::actions(v) {
                        use zakuro_core::services::hid::PadState as Pad;
                        assert!(top + 47 < y);
                        let hit = hit_test(v, fit.pointer(v, ((x + 12) as f32, (top + 16) as f32)));
                        match key {
                            Pad::A => assert!(matches!(hit, Some(Intent::Confirm))),
                            Pad::B => assert!(matches!(hit, Some(Intent::Back))),
                            _ => assert!(matches!(hit,Some(Intent::Shortcut(k)) if k==key)),
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn pointer_inverts_the_scaled_swap_at_window_and_drawable_sizes() {
        use crate::{
            controls::{hit_test, roster_slot, Intent},
            game::{Page, View},
        };
        let view = View {
            page: Page::Units,
            mode: 26,
            count: 12,
            ready: true,
            swap_sheet: true,
            shortcuts: 0x3b8,
            ..Default::default()
        };
        for (size, aspect) in [
            ((1280, 800), 16. / 10.),
            ((1920, 1080), 16. / 9.),
            ((1920, 1080), 5. / 3.),
            ((3440, 1440), 21. / 9.),
        ] {
            for pct in [70, 85, 90, 100] {
                let fit = Fit::for_view(view, pct);
                let host = fit.layout(size, aspect, false);
                let game_h = (size.1 as f32).min(size.0 as f32 / aspect);
                assert!(
                    (host.top + 720. * host.scale - (size.1 as f32 + game_h) * 0.5).abs() < 0.001
                );
                let pixels = fit.layout((size.0 * 2, size.1 * 2), aspect, false);
                for n in 0..12 {
                    let (x, y) = roster_slot(view, n);
                    let p = host
                        .point(
                            (pixels.left + (x + 80) as f32 * pixels.scale) / 2.,
                            (pixels.top + (y + 30) as f32 * pixels.scale) / 2.,
                        )
                        .unwrap();
                    assert!(matches!(hit_test(view,p),Some(Intent::Row(i)) if i as usize==n));
                }
                assert!(hit_test(view, (900., 330.)).is_none());
                assert!(matches!(
                    hit_test(view, (1120., 695.)),
                    Some(Intent::Confirm)
                ));
            }
        }
    }
    #[test]
    fn save_bars_fit_narrow_views_and_ignore_letterboxes() {
        for (size, aspect) in [
            ((1920, 1080), 16. / 9.),
            ((2560, 1440), 16. / 9.),
            ((3840, 2160), 16. / 9.),
            ((3600, 2160), 5. / 3.),
            ((3456, 2160), 16. / 10.),
            ((5040, 2160), 21. / 9.),
            ((1280, 800), 16. / 10.),
            ((1200, 720), 5. / 3.),
            ((1680, 720), 21. / 9.),
            ((1280, 720), 21. / 9.),
            ((1600, 900), 5. / 3.),
        ] {
            let l = Layout::new(size, aspect, true);
            for (start, h, y) in l.bands() {
                let (u, v) = l
                    .point(l.left + 1170. * l.scale, y + (h - 5) as f32 * l.scale)
                    .unwrap();
                assert!((u - 1170.).abs() < 0.01 && (v - (start + h - 5) as f32).abs() < 0.01);
            }
        }
        let l = Layout::new((1200, 720), 5. / 3., true);
        assert_eq!(l.top, 0.);
        assert!(l.point(50., 360.).is_none());
        assert!(l.point(75., 685.).is_some_and(|(_, v)| v > 642.));
        assert!(Layout::new((1280, 720), 21. / 9., false)
            .point(250., 45.)
            .is_none());
    }
}
