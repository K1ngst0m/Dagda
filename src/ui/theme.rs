use super::*;
use tiny_skia::IntRect;
// Matching clean and afflicted frames of the active Nekomata portrait give the
// channel multipliers. Tint the artwork only, leaving the plate and icons intact.
fn portrait_tint(ailments: u16) -> u32 {
    if ailments & (1 << 11) != 0 {
        0xff0055 // Charm
    } else if ailments & (1 << 12) != 0 {
        0x104dd6 // Dizzy
    } else if ailments & 0x200 != 0 {
        0x80600b
    } else if ailments & 0x100 != 0 {
        0xf2d823
    } else if ailments & 0x20 != 0 {
        0xb250cd // Poison
    } else {
        0xffffff
    }
}

fn party_glow(key: &str, crop: [i32; 4]) -> bool {
    key == "party" && crop == [162, 30, 86, 49]
}

impl Ui {
    pub fn prepare(&mut self, game: &Game, title: &zakuro_fs::Title) {
        let faces = crate::projection::take_faces();
        if matches!(game.view.page, Page::Load | Page::Save) {
            self.art.portrait(title, 0);
            for id in game.slot_faces.iter().flatten().flatten() {
                self.art.portrait(title, *id);
            }
        }
        if let Some(m) = game.map.as_ref().filter(|m| m.world.is_some()) {
            self.art.world(title, m.id);
        }
        if let Some(c) = game.camp.as_ref().filter(|_| {
            game.view.page == Page::Camp
                || game.view.page == Page::List && game.view.mode == crate::fusion::RECOMMENDED
        }) {
            for p in &c.pairs {
                for id in p.portraits {
                    self.art.portrait(title, id);
                }
            }
        }
        if let Some(list) = &game.list {
            if list.mode == crate::inventory::MIKADO {
                if let Some(place) = list.entries.get(usize::from(list.row)) {
                    self.art.place(title, place.id);
                }
            }
            for skill in &list.skills {
                if let Some(caster) = &skill.caster {
                    self.art.portrait(title, caster.portrait);
                }
            }
        }
        if let Some(l) = game.list.as_ref().filter(|l| {
            game.view.page == Page::List
                && matches!(
                    l.mode,
                    108 | crate::fusion::RECIPE
                        | crate::fusion::CEREMONY
                        | crate::fusion::COMPACT
                        | crate::fusion::BOOK
                        | crate::fusion::REGISTER
                        | crate::fusion::PREVIOUS
                )
        }) {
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
                for (i, slot) in b.party.iter().enumerate() {
                    let Some(unit) = slot else { continue };
                    self.art.portrait(title, unit.portrait);
                    if faces[0].is_some() && !matches!(b.mode, 46..=48) {
                        if let Some(uv) = faces[i] {
                            self.art.faces.insert(unit.portrait, uv);
                        }
                    }
                }
            }
        }
        if matches!(game.view.page, Page::Camp | Page::Units) {
            for unit in game.roster.iter().flatten() {
                self.art.portrait(title, unit.portrait);
            }
        }
    }
    // Track the cursor on each game tick, including when the display drops
    // presentations or a sparse capture skips the roster before a detail tab.
    pub fn track_portrait(&mut self, game: &Game, title: &zakuro_fs::Title) {
        if let Some(list) = game.list.as_ref().filter(|l| {
            matches!(
                l.mode,
                crate::camp::PARTNER | crate::database::PARTNER_SKILLS
            )
        }) {
            crate::projection::partner_text(
                list.partner_bio.is_some_and(|id| self.has_partner_bio(id)),
            );
        }
        if !game.view.compendium() {
            return;
        }
        let id = game
            .list
            .as_ref()
            .and_then(|list| list.entries.get(usize::from(list.row)))
            .map(|e| e.id)
            .filter(|&id| id != 0);
        let Some(id) = id else {
            crate::projection::book_selection(None);
            return;
        };
        self.art.portrait(title, id);
        crate::projection::book_split_bust(self.art.book_pose(id));
        let bounds = self
            .art
            .portraits
            .get(&id)
            .and_then(Option::as_ref)
            .map(|(pic, rect)| {
                let sx = 256. / pic.width() as f32;
                let sy = 256. / pic.height() as f32;
                [
                    rect.left() as f32 * sx,
                    rect.top() as f32 * sy,
                    rect.right() as f32 * sx,
                    rect.bottom() as f32 * sy,
                ]
            });
        crate::projection::book_selection(bounds);
    }
    fn tint(piece: &mut tiny_skia::Pixmap, tint: u32) {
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
        self.sampled_sprite(false, key, crop, dest, tint, alpha, rotation)
    }

    pub(super) fn sampled_sprite(
        &mut self,
        pixel_art: bool,
        key: &str,
        crop: [i32; 4],
        dest: [i32; 4],
        tint: u32,
        alpha: f32,
        rotation: Option<(f32, i32, i32)>,
    ) {
        if party_glow(key, crop) && rotation.is_none() {
            self.damage.track(&mut self.canvas, dest, false);
            if !self.damage.begin_draw(dest) {
                return;
            }
            return self.paint_sprite(key, crop, dest, tint, alpha, None, FilterQuality::Bilinear);
        }
        if let Some((_, cx, cy)) = rotation {
            self.damage.rotated(dest, cx, cy);
        } else if !self.damage.begin_draw(dest) {
            return;
        }
        // The ordinary cache stores bilinearly scaled sprites. Keep the
        // inset's black pixel borders intact, including on rotating marks.
        if pixel_art {
            return self.paint_sprite(
                key,
                crop,
                dest,
                tint,
                alpha,
                rotation,
                FilterQuality::Nearest,
            );
        }
        if rotation.is_none() && dest[2] * dest[3] >= 256 {
            if let Some((&name, _)) = self.art.sheets.get_key_value(key) {
                return self.cached(
                    Layer::Sprite(name, crop, tint, alpha.to_bits()),
                    dest,
                    |ui| {
                        ui.paint_sprite(
                            key,
                            crop,
                            dest,
                            tint,
                            alpha,
                            None,
                            FilterQuality::Bilinear,
                        );
                    },
                );
            }
        }
        self.paint_sprite(
            key,
            crop,
            dest,
            tint,
            alpha,
            rotation,
            FilterQuality::Bilinear,
        )
    }

    fn paint_sprite(
        &mut self,
        key: &str,
        crop: [i32; 4],
        dest: [i32; 4],
        tint: u32,
        alpha: f32,
        rotation: Option<(f32, i32, i32)>,
        quality: FilterQuality,
    ) {
        let Some(sheet) = self.art.sheets.get(key) else {
            return;
        };
        let [l, t, w, h] = crop;
        let (flip_x, flip_y) = (
            matches!(key, "map" | "seal" | "selection") && w & 0x8000 != 0,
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
        Self::tint(&mut piece, tint);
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
        if rotation.is_some() || matches!(quality, FilterQuality::Nearest) {
            let (a, cx, cy) = rotation.unwrap_or((0., x, y));
            let tf = Transform::from_scale(
                w as f32 / piece.width() as f32,
                h as f32 / piece.height() as f32,
            )
            .post_translate(x as f32, y as f32)
            .post_rotate_at(a, cx as f32, cy as f32)
            .post_concat(self.transform());
            self.canvas.draw_pixmap(
                0,
                0,
                piece.as_ref(),
                &PixmapPaint {
                    opacity: alpha,
                    quality,
                    ..Default::default()
                },
                tf,
                None,
            );
        } else {
            // A moving bar changes size each tick. Sample just its visible
            // border instead of retaining every intermediate full-size tile.
            let cache_pulse = party_glow(key, crop)
                && (self.cache.scaled.covered.is_none() || self.motion.slide() >= 1.);
            let pulse = cache_pulse.then_some(Layer::Sprite("party", crop, tint, 0));
            let clip = self.damage.clip(&self.canvas);
            if w * h >= 256
                && self
                    .cache
                    .scaled
                    .paint(&mut self.canvas, &piece, pulse, dest, alpha, clip)
            {
                return;
            }
            Self::blit(&mut self.canvas, piece.as_ref(), dest, alpha);
        }
    }
    pub(super) fn blit(canvas: &mut Pixmap, img: PixmapRef<'_>, dest: [i32; 4], opacity: f32) {
        let [x, y, w, h] = dest;
        let tf = Transform::from_row(
            w as f32 / img.width() as f32,
            0.,
            0.,
            h as f32 / img.height() as f32,
            x as f32,
            y as f32,
        );
        let tf = tf.post_scale(
            canvas.width() as f32 / W as f32,
            canvas.height() as f32 / H as f32,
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
        self.partner_icon(id, [x, y, size, size], false);
    }
    pub(super) fn partner_icon(
        &mut self,
        id: u16,
        [x, y, width, height]: [i32; 4],
        crop_to_ink: bool,
    ) {
        let key = match id {
            0x317 => "isabeau",
            0x318 => "asahi",
            0x319 => "navarre",
            0x31a => "nozomi",
            0x315 | 0x31b => "gaston",
            0x31c => "hallelujah",
            0x31d => "hallelujah2",
            0x31e => "toki",
            0x29d | 0x31f => "flynn",
            0x316 | 0x32f => "toki2",
            _ => return,
        };
        let Some(img) = self.art.sheets.get(key) else {
            return;
        };
        if crop_to_ink {
            if let Some(rect) = self.art.partner_bounds.get(key) {
                let (w, h) = (rect.width() as i32, rect.height() as i32);
                let cut = (h * width / height).clamp(1, w);
                let used = (cut * height / h).max(1);
                self.art(
                    key,
                    [rect.left() + (w - cut) / 2, rect.top(), cut, h],
                    [x + (width - used) / 2, y, used, height],
                    0xffffff,
                    1.,
                );
                return;
            }
        }
        let size = width.min(height);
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
        self.crop_face(id, [x, y, sz, sz], None, 100, 0xffffff, false);
    }
    pub(super) fn bust(&mut self, id: u16, ailments: u16, x: i32, y: i32, sz: i32) {
        self.crop_face(
            id,
            [x, y, sz, sz],
            None,
            if id == 0 { 53 } else { 89 },
            portrait_tint(ailments),
            false,
        );
    }
    pub(super) fn combat_face(&mut self, id: u16, ailments: u16, dest: [i32; 4], isolated: bool) {
        self.crop_face(
            id,
            dest,
            self.art.faces.get(&id).copied(),
            if id == 0 { 53 } else { 89 },
            portrait_tint(ailments),
            isolated,
        )
    }
    pub(super) fn roster_face(&mut self, id: u16, ailments: u16, dest: [i32; 4]) {
        let focus = self
            .art
            .roster_faces
            .get(&id)
            .or_else(|| self.art.faces.get(&id))
            .copied();
        self.crop_face(
            id,
            dest,
            focus,
            if id == 0 { 53 } else { 100 },
            portrait_tint(ailments),
            false,
        );
    }
    fn crop_face(
        &mut self,
        id: u16,
        dest: [i32; 4],
        focus: Option<[u8; 2]>,
        percent: u32,
        tint: u32,
        isolated: bool,
    ) {
        let Some(Some((pic, bounds))) = self.art.portraits.get(&id) else {
            return;
        };
        let (rect, key) = if let Some([l, t]) = focus {
            // Square inside the guest's 91x145 portrait, scaled with the
            // source sheet so that a replacement can use a higher resolution.
            let w = pic.width();
            let h = pic.height();
            let x = (u32::from(l) + 5) * w / 256;
            let y = (u32::from(t) + 8) * h / 256;
            let size = (w.min(h) * 81 / 256).max(1);
            (
                IntRect::from_xywh(x.min(w - size) as i32, y.min(h - size) as i32, size, size),
                0x10000 + u32::from(l) * 256 + u32::from(t),
            )
        } else {
            let size = (bounds.width().min(bounds.height()) * percent / 100).max(1);
            (
                IntRect::from_xywh(
                    bounds.left() + ((bounds.width() - size) / 2) as i32,
                    bounds.top(),
                    size,
                    size,
                ),
                percent,
            )
        };
        let Some(crop_rect) = rect else {
            return;
        };
        let layer = Layer::Portrait(id, key | (u32::from(isolated) << 24), tint);
        let [_, _, width, height] = dest;
        let crop_rect = if width > height {
            // Keep the eyes and mouth in frame even when the gauges and
            // the expanded stock leave very little height for each face.
            let cw = (crop_rect.height() * 3 * width as u32 / (4 * height as u32))
                .clamp(crop_rect.width(), pic.width());
            let ch = (cw * height as u32 / width as u32).max(1);
            let dx = (cw - crop_rect.width()) / 2;
            let dy = if id == 0 {
                crop_rect.height() - ch
            } else {
                (crop_rect.height() - ch) / 2
            };
            let Some(rect) = IntRect::from_xywh(
                (crop_rect.left() - dx as i32).clamp(0, (pic.width() - cw) as i32),
                crop_rect.top() + dy as i32,
                cw,
                ch,
            ) else {
                return;
            };
            rect
        } else {
            crop_rect
        };
        self.cached(layer, dest, |ui| {
            let Some(Some((pic, _))) = ui.art.portraits.get(&id) else {
                return;
            };
            let Some(mut crop) = pic.as_ref().clone_rect(crop_rect) else {
                return;
            };
            Self::tint(&mut crop, tint);
            if isolated {
                // The attack can have no card underneath. Feather the face
                // into the burst rather than exposing the square atlas crop.
                let w = crop.width() as usize;
                for (i, c) in crop.pixels_mut().iter_mut().enumerate() {
                    let pos = |v: usize| (2 * v + 1) as f32 / w as f32 - 1.;
                    let fade = ((1. - pos(i % w).powi(2) - pos(i / w).powi(2)) * 2.5).clamp(0., 1.);
                    let dim = |v| (v as f32 * fade) as u8;
                    *c = tiny_skia::PremultipliedColorU8::from_rgba(
                        dim(c.red()),
                        dim(c.green()),
                        dim(c.blue()),
                        dim(c.alpha()),
                    )
                    .unwrap();
                }
            }
            let clip = ui.damage.clip(&ui.canvas);
            if !ui
                .cache
                .scaled
                .paint(&mut ui.canvas, &crop, Some(layer), dest, 1., clip)
            {
                Self::blit(&mut ui.canvas, crop.as_ref(), dest, 1.);
            }
        });
    }
    pub(super) fn shade(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, a: u8) {
        if a == 0 || !self.damage.begin_draw([x, y, w, h]) {
            return;
        }
        if a == 255 {
            return self.rect(x, y, w, h, rgb);
        }
        if shade_grid(&mut self.canvas, [x, y, w, h], rgb, a) {
            return;
        }
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut p = Paint::default();
            p.set_color_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a);
            let tf = self.transform();
            self.canvas.fill_rect(r, &p, tf, None);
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
        self.backplate(x, y, w, h);
    }
    pub(super) fn type_size(px: f32) -> f32 {
        px + if px < 20. {
            3.0
        } else if px < 30. {
            2.25
        } else {
            1.
        }
    }
    pub(super) fn center(&mut self, x: i32, y: i32, w: i32, px: f32, c: u32, s: &str) {
        let width = self.pixels(s, px) as f32;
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
        self.focus_bar(x, y, w, h, false);
        if w >= 70 && h >= 23 && h <= 72 {
            let pulse = self.motion.pulse();
            self.art(
                "selection",
                [140, 74, 25, 20],
                [x + 2 + (4. * pulse) as i32, y + h / 2 - 10, 24, 20],
                0xbcf5ff,
                0.68 + 0.32 * pulse,
            );
        }
    }
}

#[test]
fn portrait_tints_follow_ailments_and_preserve_transparency() {
    let original = [120, 90, 60, 128, 0, 0, 0, 0];
    let mut face = Pixmap::new(2, 1).unwrap();
    for (status, rgb) in [
        (0x20, [83, 28, 48]),
        (0x120, [113, 76, 8]),
        (0x200, [60, 33, 2]),
        (0xa00, [120, 0, 20]),
        (1 << 12, [7, 27, 50]),
        (0, [120, 90, 60]),
        (1 << 11, [120, 0, 20]),
    ] {
        face.data_mut().copy_from_slice(&original);
        Ui::tint(&mut face, portrait_tint(status));
        assert_eq!(&face.data()[..3], &rgb);
        assert_eq!(&face.data()[3..], &original[3..]);
    }
}

// Match tiny-skia's low precision SrcOver for a constant colour. Do not
// replace the rounded division by an ordinary division by 255.
pub(super) fn shade_grid(canvas: &mut Pixmap, [x, y, w, h]: [i32; 4], rgb: u32, a: u8) -> bool {
    let sx = canvas.width() as f32 / W as f32;
    let sy = canvas.height() as f32 / H as f32;
    let edges = [
        x as f32 * sx,
        y as f32 * sy,
        (x + w) as f32 * sx,
        (y + h) as f32 * sy,
    ];
    let fractional = edges.iter().any(|v| v.fract() != 0.);
    if fractional
        && !(w > 0
            && h > 0
            && x >= 0
            && y >= 0
            && x + w <= W as i32
            && y + h <= H as i32
            && canvas.width().max(canvas.height()) < 8192)
    {
        return false;
    }
    let stride = canvas.width() as usize;
    let [l, t, r, b] = edges.map(|n| n as usize);
    let end_x = r.min(stride);
    let end_y = b.min(canvas.height() as usize);
    if !fractional && (l >= end_x || t >= end_y) {
        return true;
    }
    let [_, red, green, blue] = rgb.to_be_bytes();
    let premul = |c: u8| (u16::from(c) * u16::from(a) + 127) / 255;
    let src = [premul(red), premul(green), premul(blue), u16::from(a)];
    let factor = 255 - u16::from(a);
    let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
    if fractional {
        // Transform on the same 4x4 subpixel grid as tiny-skia.
        let [l, t, r, b] = edges.map(|v| ((v * 256.) as usize + 32) >> 6);
        let first = l.div_ceil(4);
        let last = r / 4;
        for y in t / 4..b.div_ceil(4) {
            let end = b.min(4 * y + 4);
            let rows = end - t.max(4 * y);
            let row = &mut pixels[y * stride..][..stride];
            // At reduced UI scales both ends of a thin stroke can fall in
            // the same device pixel. Blend their shared coverage only once.
            if l / 4 == r / 4 {
                if l < r {
                    shade_span(&mut row[last..last + 1], src, (r - l) * rows * 16);
                }
                continue;
            }
            if l % 4 != 0 {
                shade_span(&mut row[first - 1..first], src, (4 - l % 4) * rows * 16);
            }
            if last > first {
                // Only whole columns contribute 63 instead of 64 on
                // the final subscanline of a device row.
                let coverage = rows * 64 - usize::from(end % 4 == 0);
                shade_span(&mut row[first..last], src, coverage);
            }
            if r % 4 != 0 {
                shade_span(&mut row[last..last + 1], src, r % 4 * rows * 16);
            }
        }
        return true;
    }
    if a == 255 {
        for y in t..end_y {
            pixels[y * stride + l..y * stride + end_x].fill([red, green, blue, a]);
        }
        return true;
    }
    #[cfg(target_arch = "x86_64")]
    if end_x - l >= 8 && std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 is available and the clipped rows are within the canvas.
        unsafe { shade_rows(pixels, stride, [l, t, end_x, end_y], src, factor) };
        return true;
    }
    for y in t..end_y {
        shade_tail(&mut pixels[y * stride + l..y * stride + end_x], src, factor);
    }
    true
}

#[inline]
fn shade_span(pixels: &mut [[u8; 4]], src: [u16; 4], coverage: usize) {
    let c = coverage as u16;
    if src[3] == 255 {
        // For opaque paint the rasterizer uses Source and rounds once
        // after interpolation. SrcOver rounds the source separately.
        if c == 255 {
            pixels.fill(src.map(|v| v as u8));
        } else {
            let scaled = src.map(|v| v * c + 255);
            for dst in pixels {
                for i in 0..4 {
                    dst[i] = ((u16::from(dst[i]) * (255 - c) + scaled[i]) >> 8) as u8;
                }
            }
        }
    } else {
        let color = src.map(|v| (v * c + 255) >> 8);
        let factor = 255 - color[3];
        #[cfg(target_arch = "x86_64")]
        if pixels.len() >= 8 && std::is_x86_feature_detected!("avx2") {
            let n = pixels.len();
            // SAFETY: a single in-bounds row on an AVX2-capable CPU.
            unsafe { shade_rows(pixels, n, [0, 0, n, 1], color, factor) };
            return;
        }
        shade_tail(pixels, color, factor);
    }
}

#[inline]
fn shade_tail(pixels: &mut [[u8; 4]], src: [u16; 4], factor: u16) {
    for out in pixels {
        for i in 0..4 {
            out[i] = (src[i] + ((u16::from(out[i]) * factor + 255) >> 8)) as u8;
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn shade_rows(
    pixels: &mut [[u8; 4]],
    stride: usize,
    [l, t, r, b]: [usize; 4],
    src: [u16; 4],
    factor: u16,
) {
    use std::arch::x86_64::*;
    let scale = _mm256_set1_epi16(factor as i16);
    let color = _mm256_set1_epi32(i32::from_le_bytes(src.map(|v| v as u8)));
    let blend = |x| {
        _mm256_srli_epi16::<8>(_mm256_add_epi16(
            _mm256_mullo_epi16(x, scale),
            _mm256_set1_epi16(255),
        ))
    };
    let zero = _mm256_setzero_si256();
    for y in t..b {
        let (groups, tail) = pixels[y * stride + l..y * stride + r].as_chunks_mut::<8>();
        for group in groups {
            // Each group occupies exactly 32 bytes. The largest intermediate
            // (255 * 255 + 255) fits an unsigned 16-bit lane.
            unsafe {
                let p = group.as_mut_ptr().cast();
                let v = _mm256_loadu_si256(p);
                let lo = blend(_mm256_unpacklo_epi8(v, zero));
                let hi = blend(_mm256_unpackhi_epi8(v, zero));
                _mm256_storeu_si256(p, _mm256_add_epi8(color, _mm256_packus_epi16(lo, hi)));
            }
        }
        shade_tail(tail, src, factor);
    }
}

#[test]
fn translucent_fills_match_the_painter() {
    let mut dst = Pixmap::new(W, H).unwrap();
    let mut reference = dst.clone();
    for a in 1u8..255 {
        let c = [a.wrapping_mul(37), a.wrapping_mul(13), a.wrapping_mul(227)];
        assert!(shade_grid(
            &mut dst,
            [-1, 3, 31, 12],
            u32::from_be_bytes([0, c[0], c[1], c[2]]),
            a
        ));
        let mut p = Paint::default();
        p.set_color_rgba8(c[0], c[1], c[2], a);
        reference.fill_rect(
            Rect::from_xywh(-1., 3., 31., 12.).unwrap(),
            &p,
            Transform::identity(),
            None,
        );
        assert_eq!(
            &dst.data()[..15 * W as usize * 4],
            &reference.data()[..15 * W as usize * 4],
            "alpha={a}"
        );
    }
}

#[test]
fn fractional_gradient_matches_each_painted_column() {
    for (w, h) in [
        (3456, 1944),
        (1728, 972),
        (1601, 901),
        (2048, 1152),
        (2560, 1457),
    ] {
        let mut dst = Pixmap::new(w, h).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(23, 61, 102, 154));
        let mut reference = dst.clone();
        let tf = Transform::from_scale(w as f32 / W as f32, h as f32 / H as f32);
        for y in 0..9 {
            for i in 0..254 {
                let a = (1 + (i + 79 * y) % 254) as u8;
                let x = 10 + i;
                assert!(shade_grid(&mut dst, [x, y, 1, 17 + y], 0x00acec, a));
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 172, 236, a);
                reference.fill_rect(
                    Rect::from_xywh(x as f32, y as f32, 1., (17 + y) as f32).unwrap(),
                    &paint,
                    tf,
                    None,
                );
            }
            if let Some(at) = dst
                .data()
                .iter()
                .zip(reference.data())
                .position(|(a, b)| a != b)
            {
                panic!(
                    "{w}x{h} row {y}, pixel {} {} component {} got {} wanted {}",
                    at / 4 % w as usize,
                    at / 4 / w as usize,
                    at % 4,
                    dst.data()[at],
                    reference.data()[at]
                );
            }
        }
    }
}

#[test]
fn fractional_fills_match_the_painter() {
    for (w, h) in [
        (768, 432),
        (961, 541),
        (1152, 648),
        (3456, 1944),
        (1728, 972),
        (1601, 901),
        (2048, 1152),
        (2560, 1457),
        (1281, 721),
        (1440, 810),
    ] {
        let mut dst = Pixmap::new(w, h).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(23, 61, 102, 154));
        let mut reference = dst.clone();
        let tf = Transform::from_scale(w as f32 / W as f32, h as f32 / H as f32);
        for i in 0..1536 {
            let a = if i % 2 == 0 {
                255
            } else {
                (1 + i / 2 % 254) as u8
            };
            let (width, height) = match i % 7 {
                0 => (1, 1),
                1 => (1, 97),
                2 => (171, 1),
                3 => (28, 2),
                _ => (1 + i % 171, 1 + i % 36),
            };
            let x = (i * 443) % (W as i32 - width + 1);
            let y = (i * 113) % (H as i32 - height + 1);
            let rgb = (i * 7919) as u32;
            assert!(shade_grid(&mut dst, [x, y, width, height], rgb, a));
            let mut paint = Paint::default();
            paint.set_color_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a);
            reference.fill_rect(
                Rect::from_xywh(x as f32, y as f32, width as f32, height as f32).unwrap(),
                &paint,
                tf,
                None,
            );
            if i % 256 == 255 {
                if let Some(at) = dst
                    .data()
                    .iter()
                    .zip(reference.data())
                    .position(|(a, b)| a != b)
                {
                    panic!(
                        "{w}x{h} {i} pixel {} {} component {} got {} wanted {}",
                        at / 4 % w as usize,
                        at / 4 / w as usize,
                        at % 4,
                        dst.data()[at],
                        reference.data()[at]
                    );
                }
            }
        }
    }
}
