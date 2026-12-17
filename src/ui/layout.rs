//! UI is fitted inside the visible game rectangle in both window points
//! and drawable pixels. Save bars follow the two edges on narrow views.
use super::{H, W};
#[derive(Clone, Copy, PartialEq)]
enum Sheet {
    Roster,
    Details,
    Fusion,
}
// Store the displayed transform, including its anchor, so the first pointer
// event after changing settings uses the exact inverse of the last picture.
#[derive(Clone, Copy, PartialEq)]
pub struct Fit {
    percent: u8,
    anchor: (f32, f32),
    sheet: Option<Sheet>,
    book: bool,
    data: bool,
    journal: bool,
    partners: bool,
    split: u32,
}
impl Default for Fit {
    fn default() -> Self {
        Self {
            percent: 100,
            anchor: (0.5, 0.5),
            sheet: None,
            book: false,
            data: false,
            journal: false,
            partners: false,
            split: 0,
        }
    }
}
impl Fit {
    pub(super) fn roster(&self) -> bool {
        self.sheet == Some(Sheet::Roster)
    }
    pub fn for_view(view: crate::game::View, percent: u8) -> Self {
        use crate::game::Page;
        // The allocation cursor and labels share the guest stat sheet's coordinates.
        let percent = if view.page == Page::Stats && view.choice.is_none() {
            100
        } else {
            percent
        };
        let anchor = match view.page {
            Page::Battle if view.skill_grid() || view.battle_bar() => (0.5, 1.),
            Page::Battle if view.target_strip => (0.5, 0.),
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
            sheet: view.swap_sheet.then_some(if view.fusion_sheet {
                Sheet::Fusion
            } else if view.page == Page::List {
                Sheet::Details
            } else {
                Sheet::Roster
            }),
            book: view.compendium(),
            data: view.demon_data,
            journal: view.page == Page::List && view.mode == crate::journal::MODE,
            partners: view.page == Page::List
                && view.choice.is_none()
                && matches!(
                    view.mode,
                    crate::camp::PARTNER | crate::database::PARTNER_SKILLS
                ),
            // Split only through transparent space between the two groups.
            split: if view.battle_bar() {
                730
            } else if view.skill_grid() {
                416
            } else {
                0
            },
        }
    }
    pub fn for_game(game: &crate::game::Game, percent: u8) -> Self {
        let mut fit = Self::for_view(game.view, percent);
        if matches!(game.results, Some(crate::results::Summary::Stock { .. })) {
            // The two payout grids share a single 1280x720 canvas.
            fit.percent = 100;
        }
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

    pub fn layout(self, size: (u32, u32), aspect: f32, edges: bool) -> Layout {
        let (w, h) = size;
        let mut l = Layout::new((w, h), aspect, edges);
        let original = l.scale;
        l.scale *= f32::from(self.percent) / 100.;
        let dw = (original - l.scale) * W as f32;
        let dh = (original - l.scale) * H as f32;
        l.left += self.anchor.0 * dw;
        if self.split != 0 {
            let (w, h) = (w as f32, h as f32);
            let gh = h.min(w / aspect);
            let gw = gh * aspect;
            // The end tiles already carry 20 logical pixels of padding. Align
            // their visible edges to the safe area, independent of UI scale.
            let wide = (gw - gh * 16. / 9.).max(0.);
            let (side, bottom) = (0.0375, 0.04);
            let inset = (gw * side + wide * 0.09).round();
            let floor = (gh * bottom).round();
            l.scale = l.scale.min((gw - 2. * inset) / (W as f32 - 40.));
            let x = (inset - 20. * l.scale).max(0.);
            let y = (floor - 22. * l.scale).max(0.);
            l.left = (w - gw) * 0.5 + x;
            l.top = (h + gh) * 0.5 - H as f32 * l.scale - y;
            l.gap = 0.;
            l.gutter = (gw - W as f32 * l.scale - 2. * x).max(0.);
            if l.gutter <= 0.25 {
                l.gutter = 0.;
            }
            l.split = self.split;
        } else if self.book || self.data || self.partners || self.journal {
            let gh = (h as f32).min(w as f32 / aspect);
            let gw = gh * aspect;
            let (x, scale) = if self.partners {
                crate::controls::partner_layout(gw, gh, l.scale)
            } else if self.journal {
                let (inset, scale, _) = crate::journal::layout(gw, gh, l.scale);
                (inset, scale)
            } else if self.data {
                crate::controls::data_layout(gw, gh, l.scale)
            } else {
                crate::controls::book_layout(gw, gh, l.scale)
            };
            l.scale = scale;
            l.left = (w as f32 - gw) * 0.5 + x;
            l.top = (h as f32 - H as f32 * scale) * 0.5;
            l.gap = 0.;
        } else if let Some(sheet) = self.sheet {
            let gh = (h as f32).min(w as f32 / aspect);
            let gw = gh * aspect;
            let (x, y) = if sheet != Sheet::Roster {
                let fit = crate::controls::sheet_layout(gw, gh, l.scale, sheet == Sheet::Fusion);
                l.scale = fit.scale;
                // The list and detail tabs share a 278..700 band.
                let mid = if fit.separate { 489. } else { 360. };
                (fit.left, gh * 0.5 - mid * l.scale)
            } else {
                crate::controls::party_origin(gw, gh, l.scale)
            };
            l.left = (w as f32 - gw) * 0.5 + x;
            l.top = (h as f32 - gh) * 0.5 + y;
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
    split: u32,
    gutter: f32,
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
            split: 0,
            gutter: 0.,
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
    pub fn column_gap(&self, canvas_width: u32) -> [f32; 2] {
        [(self.split * canvas_width / W) as f32, self.gutter]
    }
    pub fn columns(&self) -> impl Iterator<Item = (u32, u32, f32)> {
        let split = if self.split > 0 && self.gutter > 0. {
            self.split
        } else {
            W
        };
        [
            (0, split, self.left),
            (
                split,
                W - split,
                self.left + split as f32 * self.scale + self.gutter,
            ),
        ]
        .into_iter()
        .filter(|&(_, width, _)| width > 0)
    }
    pub fn point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let x = if self.split != 0 && self.gutter > 0. {
            let end = self.left + self.split as f32 * self.scale;
            if x < end {
                x
            } else if x < end + self.gutter {
                return None;
            } else {
                x - self.gutter
            }
        } else {
            x
        };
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
    fn split_battle_rows_follow_the_game_rectangle_at_every_ui_size() {
        use crate::{
            controls::{geometry, hit_test, Intent},
            game::{Page, View},
        };
        for (size, aspect) in [
            ((1280, 800), 1.6),
            ((1280, 720), 16. / 9.),
            ((1920, 1080), 5. / 3.),
            ((3440, 1440), 21. / 9.),
        ] {
            for percent in (70..=100).step_by(5) {
                for count in 3..=8 {
                    for battle_info in [true, false] {
                        let v = View {
                            page: Page::Battle,
                            mode: 1,
                            count,
                            ready: true,
                            shortcuts: 0x227,
                            battle_info,
                            ..Default::default()
                        };
                        let fit = Fit::for_view(v, percent);
                        let ui = fit.layout(size, aspect, false);
                        let (x, y, w, _) = geometry(v);
                        let left = ui.left + ui.scale * 20.;
                        let right = size.0 as f32 - ui.left - ui.gutter - ui.scale * 1260.;
                        assert!((left - right).abs() < 1.);
                        if size == (1280, 720) && percent == 90 {
                            assert_eq!(left, 48.);
                        }
                        for i in 0..count {
                            let pt = ui
                                .point(
                                    ui.left
                                        + ui.gutter
                                        + (x + w * i32::from(i) + w / 2) as f32 * ui.scale,
                                    ui.top + (y + 12) as f32 * ui.scale,
                                )
                                .unwrap();
                            assert!(matches!(hit_test(v,pt),Some(Intent::Row(r)) if r==i));
                        }
                        if ui.gutter > 0. {
                            assert!(ui
                                .point(
                                    ui.left + 730. * ui.scale + ui.gutter / 2.,
                                    ui.top + 620. * ui.scale
                                )
                                .is_none());
                        }
                        for (kx, ky, _, _) in crate::actions::actions(v) {
                            assert!(ky + 47 < y);
                            assert!(hit_test(v, ((kx + 10) as f32, (ky + 10) as f32)).is_some());
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn short_skills_replace_the_command_tiles_without_moving_the_party() {
        use crate::{
            controls::{hit_test, skill_cell, Intent},
            game::{Page, View},
        };
        for (size, aspect) in [
            ((1280, 800), 1.6),
            ((1280, 720), 16. / 9.),
            ((3440, 1440), 21. / 9.),
        ] {
            for scale in [70, 90, 100] {
                for battle_info in [true, false] {
                    let root = View {
                        page: Page::Battle,
                        mode: 1,
                        count: 4,
                        ready: true,
                        shortcuts: 0x225,
                        battle_info,
                        ..Default::default()
                    };
                    let fit = Fit::for_view(root, scale);
                    for count in 1..=3 {
                        for row in 0..count {
                            let view = View {
                                mode: 8,
                                count,
                                row,
                                ..root
                            };
                            assert!(Fit::for_view(view, scale) == fit);
                            let layout = fit.layout(size, aspect, false);
                            assert!(hit_test(view, (128., 88.)).is_none());
                            for n in 0..count {
                                let (x, y, w, h) = skill_cell(view, n);
                                assert!(x > fit.split as i32 && x + w == 1260);
                                let tap = layout
                                    .point(
                                        layout.left
                                            + layout.gutter
                                            + (x + w / 2) as f32 * layout.scale,
                                        layout.top + (y + h / 2) as f32 * layout.scale,
                                    )
                                    .unwrap();
                                assert!(matches!(hit_test(view,tap),Some(Intent::Row(r)) if r==n));
                            }
                            let (x, y, _, _) = skill_cell(view, row);
                            assert!(
                                matches!(hit_test(view,((x-12)as f32,(y-3)as f32)),Some(Intent::Row(r)) if r==row)
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn fusion_tabs_share_the_grid_transform_and_pointer_inverse() {
        use crate::{
            controls::{geometry, hit_test, Intent},
            game::{Page, View},
        };
        let grid = View {
            page: Page::Units,
            mode: crate::fusion::COMPACT_SECOND,
            swap_sheet: true,
            fusion_sheet: true,
            ready: true,
            count: 16,
            ..Default::default()
        };
        for (w, h) in [(1280, 800), (1280, 720), (1680, 720)] {
            let aspect = w as f32 / h as f32;
            for pct in [70, 90, 100] {
                let fit = Fit::for_view(grid, pct);
                for mode in [
                    crate::database::SKILLS,
                    crate::database::PROFILE,
                    crate::fusion::PARENTS,
                    crate::fusion::INHERIT,
                ] {
                    let tab = View {
                        page: Page::List,
                        mode,
                        count: 7,
                        ..grid
                    };
                    assert!(Fit::for_view(tab, pct) == fit);
                    let pixels = fit.layout((2 * w, 2 * h), aspect, false);
                    let host = fit.layout((w, h), aspect, false);
                    let (x, y, width, step) = geometry(tab);
                    for row in [0, 6] {
                        let point = host
                            .point(
                                (pixels.left + (x + width / 2) as f32 * pixels.scale) / 2.,
                                (pixels.top + (y + step * row + step / 2) as f32 * pixels.scale)
                                    / 2.,
                            )
                            .unwrap();
                        let intent = hit_test(tab, point);
                        if mode == crate::database::PROFILE {
                            // Biography text has no selectable rows.
                            assert!(intent.is_none());
                        } else {
                            assert!(
                                matches!(intent, Some(Intent::Row(i)) if i == row as u8),
                                "{mode} {row} {point:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn field_skill_and_status_lists_stay_inside_the_sheet() {
        use crate::{
            controls::{geometry, hit_test, Intent, PARTY_FOOT},
            game::{Page, View},
        };
        for (w, h) in [(1280, 800), (1280, 720), (1200, 720), (1680, 720)] {
            let aspect = w as f32 / h as f32;
            for percent in [70, 90, 100] {
                for (mode, count) in [
                    (2, 11),
                    (crate::status::DEMON, 8),
                    (crate::status::ORDER, 9),
                    (crate::status::EQUIPMENT, 7),
                ] {
                    let view = View {
                        page: Page::List,
                        swap_sheet: true,
                        mode,
                        count,
                        ready: true,
                        ..Default::default()
                    };
                    let layout = Fit::for_view(view, percent).layout((w, h), aspect, false);
                    let (x, y, width, step) = geometry(view);
                    let right = layout.left + (x + width + 15) as f32 * layout.scale;
                    assert!(right <= w as f32 - h as f32 * 0.87 + 1.);
                    let bottom =
                        layout.top + (y + i32::from(count) * step + 16) as f32 * layout.scale;
                    assert!(bottom < h as f32 - PARTY_FOOT * layout.scale);
                    for row in [0, count - 1] {
                        let p = layout
                            .point(
                                layout.left + (x + width / 2) as f32 * layout.scale,
                                layout.top
                                    + (y + i32::from(row) * step + step / 2) as f32 * layout.scale,
                            )
                            .unwrap();
                        assert!(
                            matches!(hit_test(view,p),Some(Intent::Row(i)) if i==row),
                            "{mode} {row}"
                        );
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
                let gh = (size.1 as f32).min(size.0 as f32 / aspect);
                let space = (size.0 as f32 - gh * aspect) / 2.;
                let inset = host.left - space + crate::controls::PARTY_X as f32 * host.scale;
                assert!(inset >= 0. && inset < gh * 0.15);
                if pct >= 90 {
                    let bottom = (size.1 as f32 + gh) * 0.5 - host.top - 690. * host.scale;
                    let footer = crate::controls::PARTY_FOOT * host.scale;
                    assert!(bottom > footer && bottom - footer < gh * 0.025);
                }
                let pixels = fit.layout((size.0 * 2, size.1 * 2), aspect, false);
                for n in 0..12 {
                    let (x, y) = roster_slot(view, n);
                    let p = host
                        .point(
                            (pixels.left + (x + 35) as f32 * pixels.scale) / 2.,
                            (pixels.top + (y + 30) as f32 * pixels.scale) / 2.,
                        )
                        .unwrap();
                    assert!(matches!(hit_test(view,p),Some(Intent::Row(i)) if i as usize==n));
                }
                let (u, v) = host
                    .point(host.left + 80. * host.scale, host.top + 475. * host.scale)
                    .unwrap();
                assert!((v - 475.).abs() < 0.001);
                assert!(matches!(hit_test(view, (u, v)), Some(Intent::Shortcut(_))));
                assert!(hit_test(view, (900., 330.)).is_none());
                assert!(!matches!(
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
