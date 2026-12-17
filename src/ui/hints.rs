use super::*;
use crate::actions::implicit_hint;
use crate::preferences::{Menu, ACTIONS};
use sdl3::keyboard::Scancode as Key;
use zakuro_core::services::hid::PadState as Pad;

#[derive(Default)]
pub(super) struct Hints {
    stamp: Option<(u64, bool)>,
    labels: [String; ACTIONS.len()],
    standard: bool,
    pub(super) inspecting: bool,
    pub(super) alpha: Option<u8>,
    scratch: Vec<u8>,
    // A touch can be the first mouse event since the player used the pad.
    // It must not activate an invisible control on the previous picture.
    pub(super) hidden: Vec<[i32; 4]>,
}
impl Ui {
    pub fn pointer_allowed(&self, (x, y): (f32, f32)) -> bool {
        !self.hints.hidden.iter().any(|&[l, t, w, h]| {
            (l as f32..(l + w) as f32).contains(&x) && (t as f32..(t + h) as f32).contains(&y)
        })
    }
    pub(super) fn gamepad(&self) -> bool {
        self.hints.stamp.is_some_and(|s| s.1)
    }
    pub(super) fn compact_actions(&self) -> bool {
        self.gamepad() && self.hints.standard && !self.motion.inspecting()
    }

    pub(super) fn action_footer(&mut self, game: &Game) {
        if !(game.view.page == Page::Units && game.view.swap_sheet) {
            self.footer();
        }
    }
    // Keep the active command visible while inspecting optional controls.
    pub(super) fn command_legend(&mut self, v: crate::game::View) -> bool {
        if !self.motion.inspecting() || !v.ready || !crate::actions::command_menu(v) {
            return false;
        }
        let pad = self.gamepad();
        let actions =
            || crate::actions::actions(v).filter(|&(_, _, _, label)| !implicit_hint(label));
        let n = actions().count() as i32;
        if n == 0 {
            return false;
        }
        let step = if pad {
            112
        } else {
            crate::actions::key_width(v)
        };
        let y = crate::actions::command_keys_y(v);
        for (i, (_, _, key, label)) in actions().enumerate() {
            self.battle_key(25 + i as i32 * step, y, step, key, label);
        }
        true
    }
    fn battle_key(&mut self, x: i32, y: i32, step: i32, key: Pad, label: &str) {
        let key = self.binding(key);
        let width = (self.pixels(&key, 19.) + 12).clamp(28, 53);
        self.keycap(x, y + 7, width, 28, &key, 0xe4faff);
        self.label(
            x + width + 6,
            y + 28,
            20.,
            LIGHT,
            true,
            label,
            step - width - 12,
        );
    }
    pub(super) fn action_bar(&mut self, game: &Game) {
        if crate::actions::command_menu(game.view) {
            // These are drawn together after the party. The controller
            // legend is informational and has no separate pointer targets.
            let hidden = self.gamepad() || !self.motion.inspecting() || !game.view.ready;
            for (x, y, _, label) in crate::actions::actions(game.view) {
                if hidden || implicit_hint(label) {
                    self.hints
                        .hidden
                        .push([x, y, crate::actions::key_width(game.view), 47]);
                }
            }
            return;
        }
        for (x, y, key, label) in crate::actions::actions(game.view) {
            let v = game.view;
            // Reading the party with the stick must not summon a toolbar.
            // Mouse/keyboard users can inspect and click optional commands
            // while holding F3 or the middle mouse button.
            let swap = v.page == Page::Units && v.swap_sheet;
            let w = crate::actions::key_width(v);
            if implicit_hint(label)
                || (v.choice.is_some() && label == crate::i18n::CANCEL)
                || (swap && !self.motion.inspecting())
            {
                self.hints.hidden.push([x, y, w, 47]);
                continue;
            }
            let battle = v.page == Page::Battle
                && (crate::actions::transitioning(v)
                    || matches!(
                        label,
                        crate::i18n::AUTO | crate::i18n::ANALYZE_LABEL | crate::i18n::EFFECTS
                    )
                    || (!crate::actions::speaking(v)
                        && v.choice.is_none()
                        && label != crate::i18n::STOP_AUTO
                        && matches!(v.mode, 1 | 2 | 8 | 19)));
            if battle {
                if !self.gamepad()
                    && self.motion.inspecting()
                    && v.ready
                    && !crate::actions::transitioning(v)
                {
                    self.battle_key(x, y, w, key, label);
                } else {
                    self.hints.hidden.push([x, y, w, 47]);
                }
                continue;
            }
            self.hint(x, y + 32, w - 2, key, label, true);
        }
    }
    pub(super) fn skill_keys(&mut self, view: crate::game::View) {
        for (left, top, key, label) in crate::controls::replacement_keys(view) {
            if implicit_hint(label) || (view.choice.is_some() && label == crate::i18n::CANCEL) {
                self.hints.hidden.push([left, top, 167, 48]);
                continue;
            }
            self.hint(
                left,
                top + 30,
                164,
                key,
                label,
                view.ready || view.reading_question(),
            );
        }
    }
    pub fn input_source(&mut self, menu: &Menu) {
        let pad = menu.pad_prompts;
        let stamp = Some((menu.revision, pad));
        if self.hints.stamp == stamp {
            return;
        }
        self.hints.stamp = stamp;
        self.hints.standard = ACTIONS.iter().zip(menu.buttons).all(|(a, b)| a.3 == b);
        self.hints.labels = std::array::from_fn(|i| {
            if pad {
                menu.legends.name(menu.buttons[i])
            } else {
                key_name(menu.keys[i]).to_owned()
            }
        });
        self.invalidate();
    }
    pub(super) fn binding(&self, k: Pad) -> String {
        let idx = ACTIONS.iter().position(|(_, a, _, _)| *a == k).unwrap();
        if self.hints.stamp.is_some() {
            self.hints.labels[idx].clone()
        } else {
            key_name(ACTIONS[idx].2).to_owned()
        }
    }
    pub(super) fn hint(&mut self, x: i32, y: i32, w: i32, k: Pad, s: &str, active: bool) {
        let a = if implicit_hint(s) {
            0
        } else if k == Pad::A || k == Pad::B {
            // Transactions and stop-auto remain available during a fade.
            255
        } else {
            self.hints.alpha.unwrap_or(255)
        };
        if a == 0 {
            self.hints.hidden.push([x - 5, y - 34, w + 10, 53]);
            return;
        }
        let key = self.binding(k);
        if a == 255 {
            self.key_hint(x, y, w, &key, s, active);
            return;
        }
        // Cross-fade just the keycap footprint with the pixels it covers.
        // Multiplying the whole region's alpha would punch a hole in the
        // item header underneath it. Work in premultiplied physical pixels.
        let bounds = [x - 3, y - 33, x + w + 3, y + 16];
        let bounds = [
            bounds[0].clamp(0, 1280) as u32,
            bounds[1].clamp(0, 720) as u32,
            bounds[2].clamp(0, 1280) as u32,
            bounds[3].clamp(0, 720) as u32,
        ];
        let stride = self.canvas.width() as usize * 4;
        let [l, t, r, b] = super::damage::pixels(bounds, self.canvas.width(), self.canvas.height())
            .map(|v| v as usize);
        let line = |j: usize| j * stride + l * 4..j * stride + r * 4;
        self.hints.scratch.clear();
        for j in t..b {
            self.hints
                .scratch
                .extend_from_slice(&self.canvas.data()[line(j)]);
        }
        self.key_hint(x, y, w, &key, s, active);
        let mut src = self.hints.scratch.iter();
        let a = u32::from(a);
        for j in t..b {
            for (out, &old) in self.canvas.data_mut()[line(j)].iter_mut().zip(&mut src) {
                *out = ((u32::from(old) * (255 - a) + u32::from(*out) * a + 127) / 255) as u8;
            }
        }
    }
    pub(super) fn key_hint(&mut self, x: i32, y: i32, w: i32, key: &str, s: &str, active: bool) {
        if w < 36 || implicit_hint(s) {
            return;
        }
        if self.gamepad() && w >= 68 {
            // Fit the legend to its text instead of stretching a separate
            // metal panel behind each key. Leave touch geometry unchanged.
            let cap = (self.pixels(key, 20.) + 12).clamp(27, (w * 5 / 11).max(27));
            let width = (self.pixels(s, 21.) + cap + 26).min(w);
            let x = x + (w - width) / 2;
            let top = y - 26;
            self.shade(x, top, width, 34, 0x040912, 218);
            self.shade(x, top + 33, width, 1, 0x8fc2d4, 129);
            let ink = if active { 0xe4faff } else { 0x828791 };
            self.keycap(x + 4, top + 4, cap, 26, key, ink);
            self.center(
                x + cap + 8,
                y - 2,
                width - cap - 14,
                21.,
                if active { LIGHT } else { MUTED },
                s,
            );
            return;
        }
        let width = (self.pixels(key, 21.) + 14).clamp(31, (w * 5 / 11).max(31));
        self.key_back(x, y, w, active);
        let ink = if active { 0xffffff } else { 0x828791 };
        self.keycap(x + 5, y - 25, width, 32, key, ink);
        self.center(
            x + width + 8,
            y - 1,
            w - width - 13,
            23.,
            if active { LIGHT } else { MUTED },
            s,
        );
    }
    fn key_back(&mut self, x: i32, y: i32, w: i32, active: bool) {
        // Both layers lie on an opaque base. Cache the background as
        // one tile and always draw the live binding and caption above it.
        self.cached(Layer::KeyBack(active), [x, y - 30, w, 42], |ui| {
            ui.paint_key_back(x, y - 30, w, active);
        });
    }
    fn paint_key_back(&mut self, x: i32, top: i32, w: i32, active: bool) {
        self.rect(x, top, w, 42, 0x030407);
        self.art(
            "help",
            [204, 27, 52, 21],
            [x, top, w, 42],
            if active { 0x242834 } else { 0x15171b },
            1.,
        );
        self.art(
            "help",
            [0, 216, 50, 29],
            [x + 3, top + 3, w - 6, 36],
            0xbfcfdc,
            0.66,
        );
        self.rect(
            x + 4,
            top + 1,
            w - 8,
            1,
            if active { 0x929ba5 } else { 0x404855 },
        );
    }
    fn paired_hint(&mut self, x: i32, y: i32, w: i32, keys: [Pad; 2], label: &str) {
        self.key_back(x, y, w, true);
        let mut left = x + 5;
        for key in keys {
            let name = self.binding(key);
            let width = (self.pixels(&name, 21.) + 14).clamp(31, 64);
            self.keycap(left, y - 25, width, 32, &name, 0xffffff);
            left += width + 6;
        }
        self.center(left, y - 1, x + w - left - 4, 23., LIGHT, label);
    }
    pub(super) fn keycap(&mut self, x: i32, y: i32, w: i32, h: i32, key: &str, color: u32) {
        if self.gamepad() && key.chars().count() == 1 && w <= 36 {
            self.art(
                "help",
                [205, 0, 12, 12],
                [x - 2, y - 2, h + 4, h + 4],
                color,
                1.,
            );
        } else {
            // Chamfer the corners of the hardware key, keeping the border
            // weight independent of the binding name or language.
            self.rect(x + 3, y - 1, w - 6, h + 2, 0x000000);
            self.rect(x - 1, y + 3, w + 2, h - 6, 0x000000);
            for i in 0..h {
                let cut = (4 - i.min(h - 1 - i)).max(0);
                self.rect(
                    x + cut,
                    y + i,
                    w - 2 * cut,
                    1,
                    if i >= h - 3 { 0x97a3af } else { color },
                );
            }
        }
        self.center(x + 2, y + h / 2 + 7, w - 4, 21., 0x0b1018, key);
    }
    pub(super) fn dialogue(&mut self, view: crate::game::View, hover: Option<u8>) {
        use crate::dialogue::*;
        let mode = view.mode;
        let (origin, y) = origin(view);
        let width = width(mode);

        // Ordinary dialogue, results and single Next messages use the
        // guest's own advance cue. Keep paired prompts and special actions.
        if matches!(mode, 8 | 12 | 14 | 15) {
            self.hints
                .hidden
                .push([origin, y, actions(mode).count() as i32 * width, 49]);
            return;
        }
        for (i, (key, name)) in actions(mode).enumerate() {
            let x = origin + i as i32 * width;
            if implicit_hint(name) || name == crate::i18n::CANCEL {
                self.hints.hidden.push([x, y, width, 49]);
                continue;
            }
            if hover == Some(i as u8) {
                self.shade(x + 3, y + 5, width - 6, 37, 0x216890, 145);
            }
            if key == Pad::A && !self.gamepad() {
                self.damage
                    .track(&mut self.canvas, [x + 7, y + 41, width - 17, 2], false);
                self.shade(
                    x + 7,
                    y + 41,
                    width - 17,
                    2,
                    AQUA,
                    (110. + 120. * self.motion.pulse()) as u8,
                );
            }
            if let Some(other) = alternate(mode, key) {
                self.paired_hint(x + 5, y + 31, width - 11, [key, other], name);
            } else {
                self.hint(x + 5, y + 31, width - 11, key, name, true)
            }
        }
    }
}
fn key_name(k: Key) -> &'static str {
    match k {
        Key::Return => crate::i18n::ENTER,
        Key::Escape => "Esc",
        _ => crate::i18n::binding(k.name()),
    }
}

#[test]
fn implicit_actions_are_independent_of_their_bindings() {
    use crate::i18n::*;
    for label in [HIDE_TEXT, BACK, EXIT, OK] {
        assert!(implicit_hint(label));
    }
    for label in [STOP_AUTO, AUTO, EFFECTS, ANALYZE_LABEL, BUY, CAMERA] {
        assert!(!implicit_hint(label));
    }
}

#[test]
fn replies_and_attack_cutins_stay_clear_until_inspection() -> crate::Result<()> {
    let Some(path) = crate::developer_env("TEST_GAME") else {
        return Ok(());
    };
    let data = tempfile::tempdir()?;
    let title = zakuro_fs::Title::load(std::path::Path::new(&path))?;
    let mut ui = Ui::new(
        data.path(),
        &title,
        &Default::default(),
        false,
        &Default::default(),
        "ja",
    )?;
    let mut menu = Menu::new(Default::default(), data.path().into());
    menu.buttons.swap(0, 1);
    let mut game = Game::default();
    let v = crate::game::View {
        page: Page::Battle,
        mode: 29,
        shortcuts: 0xa00,
        ready: true,
        ..Default::default()
    };
    for pad in [true, false] {
        menu.pad_prompts = pad;
        ui.input_source(&menu);
        for held in [false, true] {
            ui.motion.request_hints(held);
            ui.canvas.data_mut().fill(0);
            ui.hints.hidden.clear();
            // The terminal calls Back "Exit". Neither half of its hidden
            // strip should accept a tap, even when controls are recalled.
            ui.command_strip(Some(crate::i18n::EXIT), crate::i18n::OK, true);
            assert!(!ui.pointer_allowed((970., 678.)));
            assert!(!ui.pointer_allowed((1120., 678.)));
            assert!(ui.canvas.data().iter().all(|&a| a == 0));
            ui.hints.hidden.clear();
            game.view = v;
            ui.action_bar(&game);
            for (x, y, _, _) in crate::actions::actions(v) {
                assert!(!ui.pointer_allowed(((x + 1) as f32, (y + 1) as f32)));
            }
            assert!(matches!(
                ui.intent_at(v, (640., 590.)),
                Some(Intent::Confirm)
            ));
            let mut reply = v;
            reply.choice = Some(0);
            reply.count = 2;
            assert!(ui.intent_at(reply, (640., 590.)).is_none());
            ui.skill_keys(crate::game::View {
                shortcuts: 0x4a00,
                ..reply
            });
            ui.dialogue(
                crate::game::View {
                    page: Page::Dialogue,
                    mode: 15,
                    ..v
                },
                Some(1),
            );
            ui.footer();
            assert!(ui.canvas.data().iter().all(|&a| a == 0));
        }
    }
    // A selected enemy remains in memory across both phases. Exercise
    // the real repaint cache, including recall and release on the same view.
    for mode in [28, 29, 16, 17, 9] {
        game.view = crate::game::View {
            mode,
            shortcuts: 0x227,
            horizontal_party: matches!(mode, 28 | 29),
            revision: u64::from(mode),
            ..v
        };
        game.battle = Some(crate::battle::Battle {
            mode,
            enemy_targets: if game.view.horizontal_party { 3 } else { 0 },
            party: [Some(Default::default()), None, None, None],
            ..Default::default()
        });
        for held in [false, true, false] {
            ui.motion.request_hints(held);
            ui.compose(&game, None, None);
            let row = ui.canvas.width() as usize * 4;
            assert!(ui.canvas.data()[..row * 580].iter().all(|&a| a == 0));
            assert_eq!(ui.canvas.data()[row * 580..].iter().any(|&a| a != 0), held);
        }
    }
    Ok(())
}

#[test]
fn compact_hints_do_not_leave_buttons_under_the_first_touch() -> crate::Result<()> {
    let Some(path) = crate::developer_env("TEST_GAME") else {
        return Ok(());
    };
    let data = tempfile::tempdir()?;
    let title = zakuro_fs::Title::load(std::path::Path::new(&path))?;
    let mut ui = Ui::new(
        data.path(),
        &title,
        &Default::default(),
        false,
        &Default::default(),
        "en",
    )?;
    let mut menu = Menu::new(Default::default(), data.path().into());
    menu.pad_prompts = true;
    ui.input_source(&menu);
    ui.footer();
    assert!(!ui.pointer_allowed((890., 672.)));
    assert!(!ui.pointer_allowed((1150., 672.)));
    assert!(ui.pointer_allowed((840., 672.)));
    let mut v = crate::game::View::default();
    v.page = crate::game::Page::Dialogue;
    v.mode = 15;
    let (x, y) = crate::dialogue::origin(v);
    ui.dialogue(v, None);
    assert!(!ui.pointer_allowed((x as f32 + 10., y as f32 + 9.)));
    assert!(!ui.pointer_allowed((1240., y as f32 + 9.)));
    // The first touch on a collapsed target must not confirm an unseen cell.
    let mut game = Game::default();
    game.view = crate::game::View {
        page: Page::Battle,
        mode: 19,
        target_strip: true,
        ready: true,
        count: 2,
        shortcuts: 0x220,
        ..Default::default()
    };
    let mut battle = crate::battle::Battle::default();
    battle.mode = 19;
    battle.party[0] = Some(crate::battle::Unit::default());
    battle.rows = vec!["Left".into(), "Right".into()];
    battle.skill = Some("Bufu".into());
    battle.enemy_targets = 1;
    game.battle = Some(battle);
    let target = (450., 685.);
    let (l, t, w, h) = crate::controls::geometry(game.view);
    assert!(matches!(
        ui.intent_at(game.view, target),
        Some(Intent::Row(0))
    ));
    ui.hints.hidden.clear();
    ui.battle(&game, None);
    for p in [
        target,
        (l as f32, t as f32),
        ((l + 2 * w - 1) as f32, (t + h - 1) as f32),
    ] {
        assert!(!ui.pointer_allowed(p));
    }
    ui.hints.hidden.clear();
    ui.motion.request_hints(true);
    ui.battle(&game, None);
    assert!(!ui.pointer_allowed(target));
    ui.motion.request_hints(false);
    game.battle.as_mut().unwrap().rows[1] = "Left".into();
    ui.hints.hidden.clear();
    ui.battle(&game, None);
    assert!(ui.pointer_allowed(target));

    let stats = crate::game::View {
        page: Page::Stats,
        count: 5,
        ready: true,
        ..Default::default()
    };
    ui.resize((1280, 800), crate::projection::TALL);
    for i in 0..5 {
        let y = 360. + (339. + 48. * f32::from(i) + 42. - 360.) * (16. / 15.);
        assert!(matches!(ui.intent_at(stats,(120.,y)),Some(Intent::Row(r)) if r==i));
    }
    for (page, mode) in [
        (Page::List, 2),
        (Page::List, crate::fusion::COMPACT),
        (Page::List, crate::fusion::INHERIT),
        (Page::Camp, 1),
        (Page::Camp, 4),
    ] {
        let v = crate::game::View {
            page,
            mode,
            count: 8,
            ready: true,
            shortcuts: 0x3a0,
            ..Default::default()
        };
        for held in [false, true, false] {
            ui.motion.request_hints(held);
            ui.hints.hidden.clear();
            ui.camp_keys(v);
            for (x, y, _, _, label) in crate::actions::camp_keys(v) {
                assert_eq!(
                    ui.pointer_allowed(((x + 20) as f32, (y + 17) as f32)),
                    held && !implicit_hint(label)
                );
            }
        }
    }
    menu.buttons.swap(0, 1);
    menu.touch();
    ui.input_source(&menu);
    assert!(!ui.compact_actions());
    game.view.mode = 1;
    game.view.target_strip = false;
    game.view.shortcuts = 0x207;
    game.view.count = 4;
    ui.hints.hidden.clear();
    ui.action_bar(&game);
    for x in [60., 210., 360.] {
        assert!(!ui.pointer_allowed((x, crate::actions::command_keys_y(game.view) as f32 + 16.)));
    }
    assert!(!ui.command_legend(game.view));
    ui.motion.request_hints(true);
    assert!(ui.command_legend(game.view));
    ui.motion.request_hints(false);
    assert!(!ui.command_legend(game.view));
    game.view.page = Page::Units;
    game.view.mode = 26;
    game.view.swap_sheet = true;
    game.view.shortcuts = 0x3b8;
    ui.hints.hidden.clear();
    ui.action_bar(&game);
    ui.action_footer(&game);
    assert!(!ui.pointer_allowed((75., 475.)));
    assert!(!ui.pointer_allowed((496., 475.)));
    ui.motion.request_hints(true);
    ui.hints.hidden.clear();
    ui.action_bar(&game);
    assert!(ui.pointer_allowed((75., 475.)));
    ui.motion.request_hints(false);
    ui.hints.hidden.clear();
    ui.footer();
    assert!(!ui.pointer_allowed((1150., 672.)));
    menu.pad_prompts = false;
    ui.input_source(&menu);
    for (mode, count) in [(1, 4), (8, 3), (8, 5), (19, 5)] {
        game.view = crate::game::View {
            page: Page::Battle,
            mode,
            count,
            target_strip: mode == 19,
            shortcuts: 0x227,
            ready: true,
            ..Default::default()
        };
        for held in [false, true, false] {
            ui.motion.request_hints(held);
            ui.hints.hidden.clear();
            ui.action_bar(&game);
            assert_eq!(ui.command_legend(game.view), held && mode == 1);
            let mut buttons = 0;
            for (x, y, _, label) in crate::actions::actions(game.view) {
                buttons += 1;
                let p = ((x + 15) as f32, (y + 19) as f32);
                assert_eq!(ui.pointer_allowed(p), held && !implicit_hint(label));
                assert!(ui.intent_at(game.view, p).is_some());
            }
            assert_eq!(buttons, 5);
            if game.view.skill_grid() {
                let (x, y, _, _) = crate::controls::skill_cell(game.view, 0);
                let p = ((x + 12) as f32, (y + 12) as f32);
                assert!(ui.pointer_allowed(p));
                assert!(matches!(ui.intent_at(game.view, p), Some(Intent::Row(0))));
            }
        }
    }
    game.view = crate::game::View {
        page: Page::Battle,
        mode: 30,
        shortcuts: 1 << 5,
        ..Default::default()
    };
    ui.hints.hidden.clear();
    ui.action_bar(&game);
    let (x, y, _, label) = crate::actions::actions(game.view).next().unwrap();
    assert_eq!(label, crate::i18n::STOP_AUTO);
    assert!(ui.pointer_allowed((x as f32 + 10., y as f32 + 10.)));
    Ok(())
}
