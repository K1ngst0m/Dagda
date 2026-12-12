use super::*;
use tiny_skia::IntRect;
impl Ui {
    pub fn prepare(&mut self, game: &Game, title: &zakuro_fs::Title) {
        if let Some(m) = game.map.as_ref().filter(|m| m.world.is_some()) {
            self.art.world(title, m.id);
        }
        if let Some(c) = game.camp.as_ref().filter(|_| game.view.page == Page::Camp) {
            for p in &c.pairs {
                for id in p.portraits {
                    self.art.portrait(title, id);
                }
            }
        }
        if let Some(l) = game
            .list
            .as_ref()
            .filter(|l| game.view.page == Page::List && l.mode == 108)
        {
            for e in &l.entries {
                if e.id != 0 {
                    self.art.portrait(title, e.id);
                }
            }
        }
        if let Some(crate::results::Summary::Stock { entries: stock, .. }) = &game.results {
            for g in stock {
                self.art.portrait(title, g.unit.portrait);
            }
        }
        if game.view.page == Page::Battle
            || (game.view.page == Page::Dialogue
                && game.view.mode == crate::dialogue::BATTLE_TUTORIAL)
        {
            if let Some(b) = &game.battle {
                for id in b.targets.iter().flatten() {
                    self.art.portrait(title, *id);
                }
                for unit in b.party.iter().flatten() {
                    self.art.portrait(title, unit.portrait);
                }
            }
        }
        if matches!(game.view.page, Page::Camp | Page::Units) {
            for unit in game.roster.iter().flatten() {
                self.art.portrait(title, unit.portrait);
            }
        }
    }
    pub(super) fn art(&mut self, key: &str, crop: [i32; 4], dest: [i32; 4], tint: u32, alpha: f32) {
        self.sprite(key, crop, dest, tint, alpha, None)
    }
    pub(super) fn sprite(
        &mut self,
        key: &str,
        crop: [i32; 4],
        dest: [i32; 4],
        tint: u32,
        alpha: f32,
        rotation: Option<(f32, i32, i32)>,
    ) {
        let Some(sheet) = self.art.sheets.get(key) else {
            return;
        };
        let [l, t, w, h] = crop;
        let (flip_x, flip_y) = (
            matches!(key, "map" | "seal") && w & 0x8000 != 0,
            matches!(key, "map" | "seal") && h & 0x8000 != 0,
        );
        let w = if flip_x { w & 0x7fff } else { w };
        let h = if flip_y { h & 0x7fff } else { h };
        let Some(mut piece) =
            IntRect::from_xywh(l, t, w as u32, h as u32).and_then(|r| sheet.clone_rect(r))
        else {
            return;
        };
        if flip_y {
            piece.pixels_mut().reverse();
        }
        if flip_x != flip_y {
            for row in piece.pixels_mut().chunks_exact_mut(w as usize) {
                row.reverse();
            }
        }
        if tint != 0xffffff {
            for c in piece.pixels_mut() {
                let m = |v: u8, s: u32| (v as u32 * ((tint >> s) & 255) / 255) as u8;
                *c = tiny_skia::PremultipliedColorU8::from_rgba(
                    m(c.red(), 16),
                    m(c.green(), 8),
                    m(c.blue(), 0),
                    c.alpha(),
                )
                .unwrap();
            }
        }
        if key == "title" && l >= 448 && w > 60 {
            for (i, c) in piece.pixels_mut().iter_mut().enumerate() {
                let u = i % w as usize;
                let f = if t == 62 { u } else { w as usize - 1 - u };
                if f < 14 {
                    let fade = |v: u8| (f * v as usize / 14) as u8;
                    *c = tiny_skia::PremultipliedColorU8::from_rgba(
                        fade(c.red()),
                        fade(c.green()),
                        fade(c.blue()),
                        fade(c.alpha()),
                    )
                    .unwrap();
                }
            }
        }
        let [x, y, w, h] = dest;
        if let Some((a, cx, cy)) = rotation {
            let tf = Transform::from_scale(
                w as f32 / piece.width() as f32,
                h as f32 / piece.height() as f32,
            )
            .post_translate(x as f32, y as f32)
            .post_rotate_at(a, cx as f32, cy as f32);
            self.canvas.draw_pixmap(
                0,
                0,
                piece.as_ref(),
                &PixmapPaint {
                    opacity: alpha,
                    quality: FilterQuality::Bilinear,
                    ..Default::default()
                },
                tf,
                None,
            );
        } else {
            Self::blit(&mut self.canvas, piece.as_ref(), dest, alpha);
        }
    }
    fn blit(canvas: &mut Pixmap, img: PixmapRef<'_>, dest: [i32; 4], opacity: f32) {
        let [x, y, w, h] = dest;
        let tf = Transform::from_row(
            w as f32 / img.width() as f32,
            0.,
            0.,
            h as f32 / img.height() as f32,
            x as f32,
            y as f32,
        );
        canvas.draw_pixmap(
            0,
            0,
            img,
            &PixmapPaint {
                opacity,
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            tf,
            None,
        );
    }
    pub(super) fn partner_face(&mut self, id: u16, x: i32, y: i32, size: i32) {
        let key = match id {
            0x317 => "isabeau",
            0x318 => "asahi",
            0x319 => "navarre",
            0x31a => "nozomi",
            0x31b => "gaston",
            0x31c => "hallelujah",
            0x31d => "hallelujah2",
            0x31e => "toki",
            0x31f => "flynn",
            0x32f => "toki2",
            _ => return,
        };
        let Some(img) = self.art.sheets.get(key) else {
            return;
        };
        let n = (img.width().min(img.height()) * 3 / 4) as i32;
        if n == 0 {
            return;
        }
        self.art(
            key,
            [(img.width() as i32 - n) / 2, img.height() as i32 - n, n, n],
            [x, y, size, size],
            0xffffff,
            1.,
        );
    }
    pub(super) fn face(&mut self, id: u16, x: i32, y: i32, sz: i32) {
        let Some(Some(pic)) = self.art.portraits.get(&id) else {
            return;
        };
        let size = pic.width().min(pic.height());
        let Some(crop) = pic.as_ref().clone_rect(
            IntRect::from_xywh(((pic.width() - size) / 2) as i32, 0, size, size).unwrap(),
        ) else {
            return;
        };
        Self::blit(&mut self.canvas, crop.as_ref(), [x, y, sz, sz], 1.);
    }
    pub(super) fn shade(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, a: u8) {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut p = Paint::default();
            p.set_color_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a);
            self.canvas.fill_rect(r, &p, Transform::identity(), None);
        }
    }
    pub(super) fn brush(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        let edge = (w / 4).min(75);
        self.art("title", [448, 62, 63, 24], [x, y, edge, h], col, 1.);
        self.art(
            "title",
            [507, 64, 4, 19],
            [x + edge, y, w - edge * 2, h],
            col,
            1.,
        );
        self.art(
            "title",
            [449, 86, 63, 24],
            [x + w - edge, y, edge, h],
            col,
            1.,
        );
    }
    pub(super) fn panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.art(
            "panel",
            [0, 12, 410, 104],
            [x - 25, y - 18, w + 50, h + 36],
            0xffffff,
            0.98,
        );
        self.shade(x, y, w, h, 0x02060b, 142);
        self.art("title", [0, 0, 320, 64], [x, y, w, h], 0x80b6c4, 0.25);
    }
    pub(super) fn center(&mut self, x: i32, y: i32, w: i32, px: f32, c: u32, s: &str) {
        let label = self.strings.get(s).map(String::as_str).unwrap_or(s);
        let width = self
            .art
            .font
            .as_ref()
            .and_then(|f| f.span(label))
            .map(|n| n as f32 * px / 20.)
            .unwrap_or_else(|| label.chars().count() as f32 * px * 0.75);
        self.label(
            x + (w - width.round() as i32).max(0) / 2,
            y,
            px,
            c,
            true,
            s,
            w,
        );
    }
    pub(super) fn cursor(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let pulse = self.motion.pulse();
        let shift = ((1. - self.motion.slide()) * 9.).round() as i32;
        let x = x + shift;
        let w = w - shift;
        self.shade(x, y, w, h, 0x033149, 185);
        self.shade(x, y, w, h, 0xb0f8ff, (self.motion.flash() * 158.) as u8);
        self.art(
            "party",
            [162, 0, 89, 30],
            [x - 3, y - 3, w + 6, h + 6],
            0x7fefff,
            0.22 + 0.20 * pulse,
        );
        self.rect(x, y, w, 1, AQUA);
        self.rect(x, y + h - 1, w, 1, AQUA);
        if w < 70 {
            return;
        }
        self.art(
            "selection",
            [140, 74, 25, 20],
            [x + 3 + (6. * pulse) as i32, y + h / 2 - 10, 25, 20],
            AQUA,
            0.58 + 0.42 * pulse,
        );
    }
}
