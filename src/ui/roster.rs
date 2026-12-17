//! The portrait and stats belong to the game. The host supplies a small
//! face selector in the same four-column order as its direction buttons.
use super::*;
use crate::battle::Unit;
use crate::controls::{
    party_cell, PARTY_PREVIEW, PARTY_X, PICKER_HELP, PICKER_LABEL, PICKER_STEP,
    PICKER_WIDTH as WIDTH,
};
use crate::i18n;

impl Ui {
    // The lower two pixels belong to the selected border. Keep both tracks
    // above it, including when the compact view has seven portrait rows.
    fn roster_tile(&mut self, u: &Unit, [x, y, w, h]: [i32; 4], deployed: bool) -> i32 {
        let step = if h < 40 { 3 } else { 4 };
        let face_h = h - 2 * step - 3;
        self.roster_face(u.portrait, u.ailments, [x, y, w, face_h]);
        if deployed || u.lost() || u.hp == 0 {
            self.shade(x, y, w, face_h, 0x05080e, 150);
            self.center(
                x,
                y + face_h / 2 + 7.min(face_h / 3),
                w,
                19.min(face_h) as f32,
                if u.hp == 0 { 0xff8473 } else { LIGHT },
                if u.lost() {
                    i18n::LOST
                } else if deployed {
                    i18n::PARTY
                } else {
                    i18n::KO
                },
            );
        }
        self.rect(x, y + face_h, w, h - face_h, 0x091217);
        for (j, (n, m, color)) in [(u.hp, u.max_hp, 0xffbc47), (u.mp, u.max_mp, 0x42edff)]
            .into_iter()
            .enumerate()
        {
            let line = y + face_h + 1 + j as i32 * step;
            self.rect(x + 2, line, w - 4, step - 1, 0x34404b);
            if n > 0 && m > 0 {
                let fill = (w - 4) * i32::from(n.min(m)) / i32::from(m);
                self.rect(x + 2, line, fill.max(1), step - 1, color);
            }
        }
        face_h
    }

    // Inspect in place. Party and Stock keep their cursor, hit regions
    // and gauge tracks, including the seven-row all-target layout.
    fn inspect_vitals(&mut self, u: &Unit, [x, y, w, h]: [i32; 4]) {
        self.shade(x, y, w, h, 0x00080e, 207);
        let names = h >= 33;
        if names {
            self.center(x + 3, y + h / 2 - 1, w - 6, 18., LIGHT, &u.name);
        }
        let half = w / 2;
        let baseline = y + h - if names { 3 } else { 1 };
        let size = if names { 20. } else { (h + 1).min(18) as f32 };
        for (left, value, color) in [
            (x, u.hp, if u.hp == 0 { 0xff8473 } else { 0xffc456 }),
            (x + half, u.mp, AQUA),
        ] {
            let text = value.to_string();
            let width = (self.measure(&text, size, true).ceil() as i32).min(half - 6);
            self.figures(
                left + (half - width) / 2,
                baseline,
                size,
                color,
                &text,
                width,
            );
        }
    }

    pub(super) fn party_preview(&mut self, game: &Game) {
        let x = PARTY_PREVIEW;
        let width = crate::controls::PARTY_RIGHT - x;
        let step = width / 4;
        for i in 0..12 {
            let row = i as i32 / 4;
            let top = [74, 216, 322][row as usize];
            if i == 0 || i == 4 {
                self.metal_row(x, top - 36, width, 33);
                self.label(
                    x + 15,
                    top - 11,
                    24.,
                    LIGHT,
                    true,
                    if i == 0 { i18n::PARTY } else { i18n::STOCK },
                    width - 130,
                );
                if i == 4 {
                    self.stock_counter(game, x + width - 100, top - 34);
                }
            }
            let left = x + 2 + i as i32 % 4 * step;
            let w = step - 3;
            let Some(u) = game.roster.get(i).and_then(Option::as_ref) else {
                self.shade(left, top, w, 102, 0x05090c, 202);
                self.outline(left, top, w, 102, 1, 0x596977);
                self.rect(left + w / 2 - 10, top + 50, 20, 2, 0x75919f);
                continue;
            };
            self.party_frame(left, top, w, 102, false);
            self.bust(u.portrait, u.ailments, left + 2, top + 2, 43);
            let badge = if u.ailments != 0 {
                self.condition_tile(u, left + w - 22, top + 4, 20);
                24
            } else {
                0
            };
            self.label(
                left + 50,
                top + 31,
                25.,
                LIGHT,
                true,
                &u.name,
                w - 53 - badge,
            );
            self.gauges(left + 10, top + 47, w - 21, u);
            let deployed = i >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id);
            if u.lost() || deployed {
                self.shade(left + 2, top + 2, w - 4, 98, 0x06101c, 183);
                self.center(
                    left,
                    top + 52,
                    w,
                    27.,
                    LIGHT,
                    if u.lost() { i18n::LOST } else { i18n::PARTY },
                );
            }
        }
    }

    pub(super) fn party_sheet(&mut self, game: &Game, hover: Option<u8>) {
        let v = game.view;
        let first = usize::from(v.stock_offset());
        let source = game.unit_source;
        if v.mode != 2 && self.motion.show_incoming() {
            if let Some(unit) = source
                .filter(|&n| n >= 4)
                .and_then(|n| game.roster.get(n)?.as_ref())
            {
                self.incoming_unit(unit, &game.source_skills);
            }
        }
        let visible = if v.unit_zoom {
            usize::from(v.count.min(28))
        } else {
            let front = v.count.min(4);
            usize::from(front) + usize::from(v.count - front).saturating_sub(first).min(8)
        };
        for i in 0..visible {
            let idx = i + if i < 4 { 0 } else { first };
            let (x, y, w, h) = party_cell(v, i);
            if i == 0 || i == 4 {
                let front = i == 0;
                let rows = if front {
                    1
                } else {
                    (visible - 4).div_ceil(4) as i32
                };
                let band = rows * (h + 5) - 5;
                self.strip(PARTY_X, y, PICKER_LABEL - 5, band);
                let label = if front { i18n::PARTY } else { i18n::STOCK };
                self.center(
                    PARTY_X,
                    y + if front { band / 2 + 8 } else { band / 2 - 4 },
                    PICKER_LABEL - 5,
                    if band > 40 { 24. } else { 19. },
                    LIGHT,
                    label,
                );
                if !front {
                    if let Some((used, limit)) = v.stock {
                        self.center(
                            PARTY_X,
                            y + band / 2 + 21,
                            PICKER_LABEL - 5,
                            21.,
                            AQUA,
                            &format!("{used}/{limit}"),
                        );
                        if limit > 8 && !v.unit_zoom {
                            for j in 0..limit.div_ceil(8) {
                                self.rect(
                                    PARTY_X + 54 - (limit.div_ceil(8) as i32) * 10
                                        + i32::from(j) * 20,
                                    y + band - 9,
                                    15,
                                    3,
                                    if first / 8 == usize::from(j) {
                                        AQUA
                                    } else {
                                        0x46596a
                                    },
                                );
                            }
                        }
                    }
                }
            }
            let current = if v.group_targets != 0 {
                v.group_targets & (1 << idx) != 0
            } else {
                usize::from(v.row) == idx
            };
            let chosen = source == Some(idx);
            let rect = [x, y, w, h];
            self.rect(x, y, w, h, 0x05090c);
            if let Some(u) = game.roster.get(idx).and_then(Option::as_ref) {
                let deployed =
                    idx >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id);
                self.art("war", [78, 32, 32, 33], rect, 0xcfd3d7, 0.95);
                let face_h = self.roster_tile(u, rect, deployed);
                let inspect = v.mode == 2 && self.motion.inspecting() && !deployed && !u.lost();
                if inspect {
                    self.inspect_vitals(u, [x, y, w, face_h]);
                } else if u.ailments != 0 {
                    self.condition_tile(u, x, y, 20.min(face_h));
                }
                if v.mode == 2 && !deployed {
                    self.shade(x, y, w, face_h, 0x31f6ff, self.motion.recovery(u.id));
                }
                if !inspect && v.party_marks & (1 << i) != 0 {
                    let mh = 16.min(face_h);
                    let mw = 3 * mh / 2;
                    self.art(
                        "party",
                        [128, 48, 24, 16],
                        [x + w - mw, y, mw, mh],
                        0xffffff,
                        1.,
                    );
                }
            } else {
                self.shade(x, y, w, h, 0x485c6b, 46);
                self.rect(x + w / 2 - 9, y + h / 2, 18, 2, 0x546369);
            }
            if current || chosen {
                self.art(
                    "party",
                    [162, 30, 86, 49],
                    [x - 6, y - 6, w + 12, h + 12],
                    0xb2ffff,
                    if current {
                        0.64 + self.motion.pulse() * 0.36
                    } else {
                        0.51
                    },
                );
                self.outline(
                    x - 2,
                    y - 2,
                    w + 4,
                    h + 4,
                    2,
                    if current { LIGHT } else { AQUA },
                );
                self.outline(x, y, w, h, 2, if current { 0x36e6ff } else { 0x0992b8 });
            } else {
                self.outline(
                    x,
                    y,
                    w,
                    h,
                    1,
                    if hover == Some(idx as u8) {
                        AQUA
                    } else {
                        0x5f727c
                    },
                );
            }
        }
        if v.mode != 2 && v.count == 4 {
            if let Some(u) = source
                .filter(|&i| i >= 4)
                .and_then(|i| game.roster.get(i)?.as_ref())
            {
                let y = party_cell(v, 0).1 + 66;
                self.strip(PARTY_X, y, WIDTH, 55);
                self.center(PARTY_X, y + 35, 108, 21., AQUA, i18n::SUMMON);
                self.roster_tile(u, [PARTY_X + PICKER_LABEL, y, PICKER_STEP - 5, 55], false);
                let text_x = PICKER_LABEL + PICKER_STEP + 10;
                self.label(
                    PARTY_X + text_x,
                    y + 35,
                    23.,
                    LIGHT,
                    true,
                    &u.name,
                    WIDTH - text_x - 10,
                );
            }
        }
        if !self.motion.inspecting() {
            let lines = self.wrap(&game.help, 22., false, WIDTH - 18, 2);
            if !lines.is_empty() {
                self.strip(PARTY_X, PICKER_HELP, WIDTH, 54);
                for (i, line) in lines.iter().enumerate() {
                    self.label(
                        PARTY_X + 9,
                        PICKER_HELP + 21 + i as i32 * 25 + if lines.len() == 1 { 12 } else { 0 },
                        22.,
                        LIGHT,
                        false,
                        line,
                        WIDTH - 18,
                    );
                }
            }
        }
        self.action_bar(game);
    }

    fn incoming_unit(&mut self, unit: &Unit, skills: &[(String, Option<u8>)]) {
        let x = PARTY_X;
        // The source stays directly under the destination row as the
        // cursor passes over empty slots. Only the preview to its right
        // changes from the outgoing member to the incoming one.
        let y = PICKER_HELP - 8 - 55 - (skills.len() as i32 * 40);
        self.strip(x, y, WIDTH, PICKER_HELP - 8 - y);
        self.label(x + 10, y + 34, 26., AQUA, true, i18n::SKILLS, WIDTH - 20);
        for (i, (name, icon)) in skills.iter().enumerate() {
            let t = y + 47 + i as i32 * 40;
            if let Some(icon) = icon {
                self.element(*icon, x + 10, t, 33);
            }
            self.label(x + 55, t + 26, 26., LIGHT, true, name, WIDTH - 58);
        }
        self.metal_row(x, 641, WIDTH, 47);
        self.center(x, 672, 108, 22., LIGHT, &format!("Lv.{}", unit.level));
        self.label(
            x + 116,
            672,
            23.,
            0xffbc47,
            true,
            &format!("HP  {} / {}", unit.hp, unit.max_hp),
            182,
        );
        self.label(
            x + 305,
            672,
            23.,
            0x42edff,
            true,
            &format!("MP  {} / {}", unit.mp, unit.max_mp),
            WIDTH - 310,
        );
    }

    pub fn track_summon(
        &mut self,
        game: &Game,
        title: &zakuro_fs::Title,
        packs: &crate::mods::textures::Live,
    ) {
        let source = game
            .unit_source
            .filter(|_| game.view.mode != 2 && self.motion.show_incoming())
            .and_then(|i| game.roster.get(i)?.as_ref())
            .map(|u| u.portrait);
        if source == self.summon.as_ref().map(|p| p.0) {
            return;
        }
        self.summon = source.and_then(|id| {
            self.art.portrait(title, id);
            Some((
                id,
                self.art
                    .summon_pose(title, id, packs.mounted().as_deref())?,
            ))
        });
        self.invalidate();
    }

    pub(super) fn compose_summon(&mut self) {
        let Some((_, pose)) = self.summon.as_ref().filter(|_| self.fit.roster()) else {
            self.preview = None;
            return;
        };
        let (w, h) = self.viewport;
        let Some(out) = self
            .preview
            .take()
            .filter(|p| p.width() == w && p.height() == h)
            .or_else(|| Pixmap::new(w, h))
        else {
            return;
        };
        let mut out = out;
        out.data_mut().fill(0);
        let k = h as f32 / pose.height() as f32;
        out.draw_pixmap(
            0,
            0,
            pose.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            Transform::from_row(k, 0., 0., k, w as f32 - pose.width() as f32 * k, 0.),
            None,
        );
        let l = self.fit.layout((w, h), w as f32 / h as f32, false);
        out.draw_pixmap(
            l.left.round() as i32,
            l.top.round() as i32,
            self.canvas.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
        self.preview = Some(out);
    }

    pub(super) fn sheet_help(&mut self, lines: &[String], width: i32) {
        if self.motion.inspecting() {
            return;
        }
        let lines = self.wrap(lines, 23., false, width - 26, 2);
        if lines.is_empty() {
            return;
        }
        self.strip(PARTY_X, 278, width, 56);
        if let [a, b] = &lines[..] {
            if self.pixels(a, 23.) < width / 2 - 30 && self.pixels(b, 23.) < width / 2 - 30 {
                self.label(PARTY_X + 12, 314, 23., LIGHT, false, a, width / 2 - 21);
                self.rect(PARTY_X + width / 2, 287, 1, 38, 0x5e8e9b);
                self.label(
                    PARTY_X + width / 2 + 19,
                    314,
                    23.,
                    LIGHT,
                    false,
                    b,
                    width / 2 - 27,
                );
                return;
            }
        }
        for (i, s) in lines.iter().enumerate() {
            self.label(
                PARTY_X + 12,
                300 + 26 * i as i32 + if lines.len() == 1 { 12 } else { 0 },
                23.,
                LIGHT,
                false,
                s,
                width - 26,
            );
        }
    }
}
