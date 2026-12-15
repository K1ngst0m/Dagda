//! Shared list furniture. Keep the corners at native scale while the
//! centre of the metal work stretches to fit localized text.
use super::*;
#[derive(Default)]
pub(super) struct Plates {
    slot_bands: Option<(Vec<u8>, Vec<u8>)>,
}
impl Ui {
    // Called on a newly cleared canvas. Only the two fixed, translucent
    // strips are reusable. Cursor animation, hints and save data stay live.
    // Resizing the drawable invalidates Plates, including fractional edges.
    pub(super) fn slot_background(&mut self, t: i32, h: i32) {
        if self.damage.replaying() {
            return;
        }
        if let Some((header, footer)) = &self.plates.slot_bands {
            let (w, h) = (self.canvas.width(), self.canvas.height());
            let stride = w as usize * 4;
            self.damage
                .include_pixels([0, 0, w, (header.len() / stride) as u32]);
            self.damage
                .include_pixels([0, h - (footer.len() / stride) as u32, w, h]);
            let dst = self.canvas.data_mut();
            let start = dst.len() - footer.len();
            dst[..header.len()].copy_from_slice(header);
            dst[start..].copy_from_slice(footer);
            return;
        }
        self.shade(0, 0, 1280, 44, 0x000305, 227);
        self.art("title", [0, 0, 320, 41], [0, 0, 1280, 44], 0x92ddff, 0.42);
        self.shade(0, t - 7, 1280, h + 14, 0x01050b, 223);
        self.art(
            "title",
            [0, 0, 320, 58],
            [0, t - 7, 1280, h + 14],
            0x82c0e0,
            0.57,
        );
        let sy = self.density().1;
        let stride = self.canvas.width() as usize * 4;
        let top = (44. * sy).ceil() as usize * stride;
        let bottom = ((t - 7) as f32 * sy).floor() as usize * stride;
        let data = self.canvas.data();
        self.plates.slot_bands = Some((data[..top].to_vec(), data[bottom..].to_vec()));
    }

    pub(super) fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, n: i32, color: u32) {
        self.rect(x, y, w, n, color);
        self.rect(x, y + h - n, w, n, color);
        self.rect(x, y + n, n, h - 2 * n, color);
        self.rect(x + w - n, y + n, n, h - 2 * n, color);
    }
    pub(super) fn backplate(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.shade(x - 3, y - 3, w + 6, 3, 0, 228);
        self.shade(x - 3, y + h, w + 6, 4, 0, 228);
        self.shade(x - 3, y, 3, h, 0, 228);
        self.shade(x + w, y, 3, h, 0, 228);
        self.cached(Layer::Panel, [x, y, w, h], |ui| ui.paint_panel(x, y, w, h));
    }
    fn paint_panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x, y, w, h, 0x111318);
        self.art("panel", [0, 7, 410, 110], [x, y, w, h], 0xe0f4ff, 0.85);
        self.art(
            "list",
            [120, 109, 136, 19],
            [x, y, w, h.min(61)],
            0xadc1dd,
            0.7,
        );
        self.art(
            "list",
            [142, 90, 110, 18],
            [x, y + h - h.min(35), w, h.min(35)],
            0xaac7da,
            0.45,
        );
        self.outline(x, y, w, h, 2, 0x59606b);
        self.rect(x + 1, y + 1, w - 2, 1, 0xb5bec5);
        self.rect(x + 1, y + h - 2, w - 2, 1, 0x2e3743);
    }
    // Full-bleed pieces of a continuous menu. No transparent rim or
    // independent outer frame between adjacent strips.
    pub(super) fn strip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.menu_strip([x, y, w, h], None);
    }
    pub(super) fn menu_strip(&mut self, bounds: [i32; 4], covered: Option<[i32; 4]>) {
        self.cached(Layer::Strip(covered), bounds, |ui| {
            let [x, y, w, h] = bounds;
            ui.rect(x, y, w, h, 0x07090b);
            ui.art("panel", [0, 11, 410, 110], bounds, 0xffffff, 0.95);
        });
    }
    pub(super) fn metal_row(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.cached(Layer::Row, [x, y, w, h], |ui| ui.paint_row(x, y, w, h));
    }
    fn paint_row(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x, y, w, h, 0x171a1e);
        self.art(
            "selection",
            [364, 64, 53, 13],
            [x + 1, y + 1, w - 2, h - 2],
            0xffffff,
            0.43,
        );
        self.art(
            "war",
            [78, 32, 32, 33],
            [x + 1, y + 1, w - 2, h - 2],
            0x808d9c,
            0.39,
        );
        self.rect(x + 2, y + h - 4, w - 4, 2, 0x131a20);
        self.outline(x, y, w, h, 1, 0x75bad2);
        self.rect(x + 1, y + 1, w - 2, 1, 0x556980);
    }
    pub(super) fn list_bars(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        count: usize,
        active: Option<usize>,
    ) {
        for n in 0..count {
            if Some(n) != active {
                self.metal_row(x, y + h * n as i32, w, h);
            }
        }
        if let Some(n) = active.filter(|n| *n < count) {
            let bump = (11. + 7. * self.motion.slide()) as i32;
            self.focus_bar(x - bump, y + h * n as i32 - 3, w + bump, h + 6, true);
        }
    }
    pub(super) fn focus_bar(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        let p = self.motion.pulse();
        let line = if raised { 3 } else { 2 };
        self.shade(x - 3, y - 3, w + 6, h + 7, 0x030609, 245);
        // The opaque centre is painted immediately after the halo.
        // Fractional edges still need the original antialiased background.
        let previous = self.cache.scaled.covered;
        let (sx, sy) = self.density();
        if sx.fract() == 0. && sy.fract() == 0. {
            self.cache.scaled.covered = Some([
                x.max(0) as usize * sx as usize,
                y.max(0) as usize * sy as usize,
                (x + w).max(0) as usize * sx as usize,
                (y + h).max(0) as usize * sy as usize,
            ]);
        }
        self.art(
            "party",
            [162, 30, 86, 49],
            [x - 10, y - 9, w + 20, h + 18],
            0xccffff,
            0.65 + 0.31 * p,
        );
        self.cache.scaled.covered = previous;
        self.rect(x, y, w, h, 0x02060a);
        let bloom = (w * 2 / 5).clamp(12, 155);
        self.art(
            "list",
            [117, 109, 139, 19],
            [x + w - bloom, y + 2, bloom, h - 4],
            0x69dfff,
            0.95,
        );
        let shift = ((1. - self.motion.slide()) * 9.) as i32;
        for i in 0..bloom {
            let v = i as f32 / bloom as f32;
            self.shade(
                x + w - bloom + i,
                y + 2,
                1,
                h - 4,
                0x00acec,
                (v * v * (140. + 50. * p)) as u8,
            );
        }
        self.shade(x, y, w, h, 0xcafaff, (self.motion.flash() * 175.) as u8);
        self.outline(x, y, w, h, line, if raised { 0xf3ffff } else { 0x7ee8ff });
        self.outline(x + line, y + line, w - 2 * line, h - 2 * line, 1, 0x0a96d1);
        if raised {
            let gleam = (w / 4).min(88);
            self.rect(x + shift, y, gleam, line, 0xffffff);
        }
    }
    pub(super) fn scroll_rail(
        &mut self,
        x: i32,
        y: i32,
        h: i32,
        offset: usize,
        visible: usize,
        total: usize,
    ) {
        if total <= visible || h < 48 {
            return;
        }
        self.rect(x - 1, y, 22, h, 0x101116);
        self.outline(x, y + 17, 20, h - 34, 2, 0x929fa7);
        let track = h - 40;
        let thumb = (track * visible as i32 / total as i32).max(16).min(track);
        let top = y
            + 20
            + (track - thumb) * offset.min(total - visible) as i32 / (total - visible) as i32;
        self.rect(x + 4, top, 12, thumb, 0xffffff);
        self.rect(x + 12, top, 4, thumb, 0xb7c2c9);
        self.art("list", [32, 13, 11, 6], [x - 1, y + 1, 22, 13], LIGHT, 1.);
        self.art(
            "list",
            [32, 20, 11, 7],
            [x - 1, y + h - 15, 22, 14],
            LIGHT,
            1.,
        );
    }
    pub(super) fn price_mp(&mut self, x: i32, y: i32, cost: u32, blocked: bool, big: bool) {
        self.mp_badge(x, y, cost, blocked, if big { 36 } else { 30 });
    }
    fn mp_badge(&mut self, x: i32, y: i32, cost: u32, blocked: bool, h: i32) {
        let big = h > 30;
        let y = y - h / 2;
        let w = if big { 96 } else { 84 };
        self.rect(x, y, w, h, 0x010205);
        self.outline(x, y, w, h, 1, 0x58626f);
        self.rect(x + 2, y + 1, w - 4, 2, 0x0b1014);
        self.center(
            x + 1,
            y + h - 6,
            w - 42,
            (h - 4) as f32,
            if blocked { 0xff725a } else { LIGHT },
            &cost.to_string(),
        );
        self.center(
            x + w - 43,
            y + h - 6,
            41,
            if big { 23. } else { 20. },
            if blocked { MUTED } else { 0x47deff },
            "MP",
        );
    }
    pub(super) fn affinity_icon(
        &mut self,
        idx: u8,
        x: i32,
        y: i32,
        size: i32,
        rank: i8,
        selected: bool,
    ) {
        self.rect(x - 1, y - 1, size + 2, size + 2, 0x000000);
        self.element(idx, x + 1, y + 1, size - 2);
        if selected {
            self.outline(x - 2, y - 2, size + 4, size + 4, 2, LIGHT);
        }
        if rank != 0 {
            let w = if selected { 37 } else { 32 };
            let right = x + size + if size <= 33 { 9 } else { 5 };
            let px = if selected { 26. } else { 23. };
            self.shade(right - w, y + size - 16, w, 18, 0x000000, 180);
            self.center(
                right - w,
                y + size + 1,
                w,
                px,
                if rank > 0 { 0xb6ff00 } else { 0xff4a43 },
                &format!("{rank:+}"),
            );
        }
    }
}

impl Ui {
    pub(super) fn list_frame(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        list: &crate::inventory::List,
        selected: bool,
    ) {
        let n = list.entries.len();
        self.list_bars(x, y, w, h, n, selected.then_some(list.row as usize));
        self.scroll_rail(
            x + w + 3,
            y,
            h * n as i32,
            list.start as usize,
            n,
            list.total as usize,
        );
    }
    pub(super) fn skill_strip(
        &mut self,
        bounds: (i32, i32, i32, i32),
        entry: &crate::inventory::Entry,
        info: &crate::inventory::SkillInfo,
        on: bool,
    ) {
        self.tinted_skill_strip(bounds, entry, info, on, None);
    }

    pub(super) fn tinted_skill_strip(
        &mut self,
        (x, mid, w, h): (i32, i32, i32, i32),
        entry: &crate::inventory::Entry,
        info: &crate::inventory::SkillInfo,
        on: bool,
        tint: Option<u32>,
    ) {
        let tall = h > 37;
        let mut left = x + if on { -8 } else { 8 };
        let mut right = x + w - 7;
        let size = if on { h - 7 } else { h - 10 };
        let mut blocked = false;
        if let Some(caster) = &info.caster {
            blocked = caster.blocked || caster.short_mp;
            self.rect(left - 1, mid - size / 2 - 1, size + 2, size + 2, 0x595561);
            self.bust(caster.portrait, caster.ailments, left, mid - size / 2, size);
            if caster.ailments & 0x20 != 0 {
                self.art(
                    "status",
                    [24, 0, 12, 12],
                    [left - 3, mid + size / 2 - 12, 14, 14],
                    0xffffff,
                    1.,
                );
            }
            self.outline(
                left - 1,
                mid - size / 2 - 1,
                size + 2,
                size + 2,
                1,
                if on { LIGHT } else { 0xac8bbe },
            );
            left += size + 8;
        }
        if let Some(icon) = entry.icon {
            self.affinity_icon(icon, left, mid - size / 2, size, info.rank, on);
        }
        left += size + 14;
        if entry.marker == crate::inventory::Marker::Moving {
            right -= 80;
            self.center(right, mid + 8, 78, 22., 0xffdb60, crate::i18n::MOVE);
        } else if let Some(cost) = info.cost {
            let big = on && tall;
            right -= if big { 96 } else { 84 };
            self.mp_badge(
                right,
                mid,
                cost,
                info.caster.as_ref().is_some_and(|c| c.short_mp),
                if big { 36 } else { (h - 2).min(30) },
            );
        }
        if let Some(caster) = &info.caster {
            right -= 131;
            self.center(
                right + 1,
                mid + 8,
                128,
                23.,
                if blocked { MUTED } else { LIGHT },
                &caster.name,
            );
        }
        self.label(
            left,
            mid + if on { 10 } else { 8 },
            if on { 30. } else { 25. },
            if blocked {
                0x939393
            } else if on {
                AQUA
            } else {
                tint.unwrap_or(LIGHT)
            },
            true,
            &entry.name,
            right - left - 7,
        );
    }
}
