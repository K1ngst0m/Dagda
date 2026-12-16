use super::*;
use crate::results::Summary;

// The result task steps each of six stock rows, then the partners, one
// tick apart. The original adds the current row translation for *each*
// portrait, including those drawn offscreen. Use the same curve in 3DS
// pixels and scale only the final displacement to the four-column strip.
fn slide(tick: u8, row: usize) -> i32 {
    const CURVE: [i32; 11] = [320, 265, 215, 170, 130, 95, 65, 40, 20, 5, 0];
    let step = usize::from(tick).saturating_sub(3 + row);
    CURVE[step.min(CURVE.len() - 1)]
}

#[test]
fn result_rows_follow_the_roll_in_until_the_first_reward() {
    assert_eq!(slide(3, 0), 320);
    assert_eq!(slide(9, 0), 65);
    assert_eq!(slide(11, 0) * 4 + slide(11, 1), 120);
    assert_eq!(slide(13, 0), 0);
    assert_eq!(slide(13, 1) * 3 + slide(13, 6), 145);
    assert_eq!(slide(18, 6), 5);
    assert_eq!(slide(21, 8), 0);
}

// Leave room for the caption. The wider database sheets fit all
// eight icons in a row, while a level-up overlay can wrap once.
fn learnable_grid(width: i32, count: usize) -> (usize, i32, i32) {
    let available = (width - 125).max(36);
    let columns = count.clamp(1, (available / 34) as usize);
    let stride = (available / columns as i32).min(41);
    let extra = count.div_ceil(columns).saturating_sub(1) as i32 * 27;
    (columns, stride, extra)
}

#[test]
fn learnable_icons_stay_inside_their_panel() {
    for w in [290, 418, 450, 510] {
        for count in 0..=8 {
            let (cols, stride, extra) = learnable_grid(w, count);
            assert!(125 + cols as i32 * stride <= w);
            assert_eq!(extra, if w == 290 && count > 4 { 27 } else { 0 });
        }
    }
}

impl Ui {
    pub(super) fn learnable(&mut self, x: i32, bottom: i32, w: i32, learnable: &[Option<u8>]) {
        self.label(
            x + 8,
            bottom + 33,
            21.,
            AQUA,
            true,
            crate::i18n::LEARNABLE,
            108,
        );
        if learnable.is_empty() {
            self.label(
                x + 130,
                bottom + 33,
                21.,
                PALE,
                true,
                crate::i18n::NONE,
                w - 134,
            );
        }
        let (cols, stride, _) = learnable_grid(w, learnable.len());
        for (i, icon) in learnable.iter().enumerate() {
            let l = x + 125 + (i % cols) as i32 * stride;
            let bottom = bottom + (i / cols) as i32 * 27;
            if let Some(idx) = icon {
                self.element(*idx, l, bottom + 14, 21);
            }
            self.label(l + 22, bottom + 32, 19., LIGHT, true, "?", stride - 22);
        }
    }
    pub(super) fn results(
        &mut self,
        summary: &Summary,
        view: crate::game::View,
        hover: Option<u8>,
    ) {
        match summary {
            Summary::Points(total) => {
                self.panel(728, 283, 422, 69);
                self.label(752, 327, 28., LIGHT, true, crate::i18n::APP_POINTS, 268);
                self.center(1010, 327, 129, 31., AQUA, &total.to_string());
            }
            Summary::Stock {
                entrance,
                entries,
                partners,
                last_card,
                ..
            } => {
                // Both columns of Obtained and the partner stay entirely
                // guest-rendered, including their reveal and level-up effects.
                let cols =
                    crate::results::reserve_columns(*last_card, entries.len(), partners.len());
                let rows = (entries.len().div_ceil(cols) + partners.len().div_ceil(cols)) as i32;
                let h = (300 / rows.max(1)).min(68);
                let mut y = 282 - rows * h / 2;
                let width = 110 + cols as i32 * 135;
                let left = 1260 - width;
                self.strip(left, y - 9, width, rows * h + 19);
                let mut offset = 0;
                for (group, label, human) in [
                    (entries, crate::i18n::STOCK, false),
                    (partners, crate::i18n::PARTNER, true),
                ] {
                    if group.is_empty() {
                        continue;
                    }
                    self.rect(left + 10, y, width - 20, 1, RULE);
                    self.label(
                        left + 13,
                        y + (h / 2 + 6).min(30),
                        20.,
                        AQUA,
                        true,
                        label,
                        82,
                    );
                    for (i, g) in group.iter().enumerate() {
                        offset += slide(*entrance, i / 4 + if human { 6 } else { 0 });
                        let x = left + 99 + (i % cols) as i32 * 135 + offset * 135 / 74;
                        if x >= 1280 {
                            continue;
                        }
                        let top = y + (i / cols) as i32 * h;
                        let sz = (h - 7).min(47);
                        if human {
                            self.partner_face(g.unit.id, x, top + 3, sz);
                        } else {
                            self.face(g.unit.portrait, x, top + 3, sz);
                        }
                        if g.raised {
                            self.shade(x, top, 129, h - 1, 0x159ab5, 85);
                            let edge = (sz - 1).clamp(11, 22);
                            let ax = x + sz - edge + 1;
                            let ay = top + h - edge - 2;
                            self.shade(ax - 1, ay - 1, edge + 2, edge + 2, 0x241702, 229);
                            for dy in 0..edge / 2 {
                                self.rect(ax + edge / 2 - dy, ay + dy, dy * 2 + 1, 1, 0xffd440);
                            }
                            self.rect(
                                ax + edge / 3,
                                ay + edge / 2,
                                edge - 2 * (edge / 3),
                                edge / 2,
                                0xffd440,
                            );
                        } else if !human && g.unit.ailments != 0 {
                            let tile = sz.min(24);
                            self.condition_tile(&g.unit, x, top + sz + 3 - tile, tile);
                        }
                        if g.flash > 0 {
                            self.shade(x, top, 129, h - 1, 0x86f8ff, (g.flash * 5).min(120));
                        }
                        let left = x + sz + 3;
                        let w = 125 - sz;
                        let ink = if g.raised { 0xffdd62 } else { LIGHT };
                        let xp_ink = if g.raised { PALE } else { 0xa7b7c7 };
                        let level = format!("Lv. {}", g.unit.level);
                        let xp = format!("+{}", g.xp);
                        // At four rows the portrait leaves room for six-digit
                        // XP only if the level has a separate baseline.
                        if h >= 40 {
                            if h >= 56 {
                                self.label(left, top + 17, 18., LIGHT, true, &g.unit.name, w);
                            }
                            self.figures(left, top + h - 27, 18., ink, &level, w);
                            self.figures(left, top + h - 8, 21., xp_ink, &xp, w);
                        } else {
                            let baseline = top + h / 2 + 3;
                            let size = (h - 5).min(18) as f32;
                            self.figures(left, baseline, size, ink, &level, 39);
                            self.figures(left + 42, baseline, size, xp_ink, &xp, w - 42);
                        }
                        self.rect(left, top + h - 5, w, 3, RULE);
                        self.rect(left, top + h - 5, w * g.progress as i32 / 44, 3, AQUA);
                    }
                    y += h * (group.len().div_ceil(cols) as i32);
                }
            }
            Summary::Level { list, .. } => {
                let (x, y, w, h) = crate::controls::geometry(view);
                let bottom = y + h * i32::from(view.count);
                let (_, _, extra) = learnable_grid(w, list.learnable.len());
                self.panel(x - 11, y - 44, w + 22, bottom - y + 98 + extra);
                self.label(x + 10, y - 13, 24., AQUA, true, crate::i18n::SKILLS, w - 20);
                for (i, e) in list.entries.iter().enumerate() {
                    let t = y + i as i32 * h;
                    let selected = i == usize::from(list.row);
                    if selected {
                        self.focus_bar(x, t, w, h - 1, false);
                    } else {
                        self.metal_row(x, t, w, h - 1);
                    }
                    if hover == Some(i as u8) {
                        self.rect(x, t, 4, h - 1, AQUA);
                    }
                    let inset = if selected { 16 } else { 0 };
                    self.skill_strip(
                        (x + inset, t + h / 2, w - inset, h),
                        e,
                        list.skills.get(i).unwrap_or(&Default::default()),
                        selected,
                    );
                }
                self.learnable(x, bottom, w, &list.learnable);
                self.floating_help(x - 11, bottom + extra + 56, w + 22, &list.help);
                self.dialogue(view, None);
                return;
            }
        }
        self.dialogue(view, hover);
    }
}
impl Ui {
    pub(super) fn allocate(&mut self, game: &Game, hover: Option<u8>) {
        use zakuro_core::services::hid::PadState as Pad;
        let Some(s) = game.stats.as_ref() else { return };
        if game.choices.is_some() {
            return;
        }
        let (x, y, _, h) = crate::controls::geometry(game.view);
        // The guest fills its empty change cells as points are spent.
        // Keep both the current value and its animated delta guest-rendered.
        let scale = self.sheet_scale;
        let sy = |y: i32| (360. + (y - 360) as f32 * scale).round() as i32;
        let gutter = (640. + (x - 640) as f32 * scale).round() as i32;
        self.label(544, sy(71), 22., AQUA, true, crate::i18n::REMAINING, 142);
        self.center(
            686,
            sy(71),
            128,
            25.,
            LIGHT,
            &format!("{} / {}", s.remaining, s.total),
        );
        for i in 0..s.values[2..].len() {
            let mid = sy(y + i as i32 * h + h / 2);
            if s.ready && i == usize::from(s.row) {
                let pulse = self.motion.pulse();
                self.art(
                    "selection",
                    [140, 74, 25, 20],
                    [gutter - 5 + (4. * pulse) as i32, mid - 11, 30, 24],
                    0xbcf5ff,
                    0.72 + 0.28 * pulse,
                );
            }
            if hover == Some(i as u8) {
                self.rect((gutter - 6).max(0), mid - 17, 4, 34, LIGHT);
            }
        }
        if s.ready {
            if !s.help.is_empty() {
                // The tutorial ticker can occupy the entire bottom rail.
                // Continue the guest resistance strip up to Nanashi's pose.
                let x = (640. - 115. * scale).round() as i32;
                let top = sy(242);
                let lines = self.wrap(&s.help, 21., false, 276, 3);
                self.shade(x, top, 296, sy(327) - top, BG, 209);
                for (j, text) in lines.iter().enumerate() {
                    self.label(
                        x + 10,
                        sy(284) + 7 + (2 * j as i32 + 1 - lines.len() as i32) * 12,
                        21.,
                        LIGHT,
                        false,
                        text,
                        276,
                    );
                }
            }
            if !self.motion.inspecting() {
                self.hints.hidden.push([860, 632, 390, 75]);
                return;
            }
            self.hint(869, 679, 164, Pad::B, crate::i18n::RESET, true);
            self.hint(1055, 679, 173, Pad::A, crate::i18n::ALLOT, true);
        }
    }
}

#[test]
fn reserve_xp_keeps_its_last_digit_at_every_row_count() -> crate::Result<()> {
    use crate::{battle::Unit, results::Gain};
    let Some(path) = crate::developer_env("TEST_GAME") else {
        return Ok(());
    };
    let root = tempfile::tempdir()?;
    let title = zakuro_fs::Title::load(std::path::Path::new(&path))?;
    let mut ui = Ui::new(
        root.path(),
        &title,
        &Default::default(),
        false,
        &Default::default(),
        "en",
    )?;
    let gain = |xp| Gain {
        unit: Unit {
            level: 61,
            ..Default::default()
        },
        xp,
        progress: 24,
        raised: true,
        flash: 0,
    };
    for scale in [1, 2] {
        ui.resize((W * scale, H * scale), 16. / 9.);
        for rows in 1_usize..=9 {
            let mut render = |xp| {
                let stock = rows.saturating_sub(2).min(6);
                let mut partners: Vec<_> = (0..4 * (rows - stock)).map(|_| gain(0)).collect();
                partners.last_mut().unwrap().xp = xp;
                let summary = Summary::Stock {
                    entrance: 21,
                    entries: (0..4 * stock).map(|_| gain(0)).collect(),
                    partners,
                    rewards: vec![],
                    last_card: 0,
                };
                ui.canvas.fill(tiny_skia::Color::TRANSPARENT);
                ui.results(&summary, Default::default(), None);
                ui.canvas
                    .clone_rect(
                        tiny_skia::IntRect::from_xywh(
                            1164 * scale as i32,
                            (282 + rows as i32 * (300 / rows as i32).min(68) / 2 - 66)
                                * scale as i32,
                            85 * scale,
                            68 * scale,
                        )
                        .unwrap(),
                    )
                    .unwrap()
            };
            assert!(
                render(215046).data() != render(215047).data(),
                "{rows} rows, {scale}x"
            );
        }
    }
    Ok(())
}
