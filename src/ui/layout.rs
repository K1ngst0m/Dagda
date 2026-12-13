//! UI is fitted inside the visible game rectangle in both window points
//! and drawable pixels. Save bars follow the two edges on narrow views.
use super::{H, W};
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
