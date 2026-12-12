use super::*;
use crate::preferences::{Menu, ACTIONS};
use sdl3::{gamepad::Button, keyboard::Scancode as Key};
use zakuro_core::services::hid::PadState as Pad;

#[derive(Default)]
pub(super) struct Hints {
    stamp: Option<(u64, bool)>,
    labels: [String; ACTIONS.len()],
}
impl Ui {
    pub(super) fn action_footer(&mut self, game: &Game) {
        self.footer(
            crate::actions::enabled(game.view, Pad::B),
            crate::actions::enabled(game.view, Pad::A),
        );
    }
    pub(super) fn action_bar(&mut self, game: &Game) {
        for (x, y, key, label) in crate::actions::actions(game.view) {
            let w = crate::actions::KEY_WIDTH;
            self.shade(x, y, w - 1, 47, BG, 222);
            self.rect(x, y, w - 1, 1, RULE);
            self.hint(x + 4, y + 32, w - 9, key, label, true);
        }
    }
    pub fn input_source(&mut self, menu: &Menu, pad: bool) {
        let stamp = Some((menu.revision, pad));
        if self.hints.stamp == stamp {
            return;
        }
        self.hints.stamp = stamp;
        self.hints.labels = std::array::from_fn(|i| {
            if pad {
                match menu.buttons[i] {
                    Button::RightStick => "RS",
                    Button::South => "A",
                    Button::North => "Y",
                    Button::East => "B",
                    Button::West => "X",
                    Button::LeftShoulder => "LB",
                    Button::RightShoulder => "RB",
                    other => return other.string().to_owned(),
                }
                .to_owned()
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
        let key = self.binding(k);
        let width = (key.len() as i32 * 13 + 11).clamp(33, w / 2);
        self.center(x, y, width, 21., if active { AQUA } else { MUTED }, &key);
        self.center(
            x + width,
            y,
            w - width,
            22.,
            if active { LIGHT } else { MUTED },
            s,
        );
    }
    pub(super) fn dialogue(&mut self, mode: u8, hover: Option<u8>) {
        use crate::dialogue::*;
        let origin = left(mode);
        let y = top(mode);
        self.panel(origin - 9, y, actions(mode).count() as i32 * WIDTH + 16, 49);
        for (i, (key, name)) in actions(mode).enumerate() {
            let x = origin + i as i32 * WIDTH;
            if i != 0 {
                self.rect(x, y + 10, 1, 26, RULE);
            }
            if hover == Some(i as u8) {
                self.shade(x + 3, y + 5, WIDTH - 6, 37, 0x216890, 145);
            }
            if key == Pad::A {
                self.shade(
                    x + 7,
                    y + 41,
                    WIDTH - 17,
                    2,
                    AQUA,
                    (110. + 120. * self.motion.pulse()) as u8,
                );
            }
            self.hint(x + 5, y + 31, WIDTH - 11, key, name, true)
        }
    }
}
fn key_name(k: Key) -> &'static str {
    match k {
        Key::Return => "Enter",
        Key::Escape => "Esc",
        _ => k.name(),
    }
}
