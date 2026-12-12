//! Dungeons sample shoulder buttons at 30 Hz and ignore the C stick.
//! Feed the game's own horizontal camera controls in whole polling
//! intervals. No camera matrix edits or guest timing changes are needed.
use crate::map::Map;
use zakuro_core::services::hid::{InputState, PadState as Pad};

#[derive(Default)]
pub struct Look {
    motion: f32,
    stick: f32,
    second: Option<Pad>,
}
impl Look {
    pub fn update(&mut self, map: Option<&Map>, input: &mut InputState, mouse: f32, toggle: bool) {
        let active = map.is_some_and(Map::free_look)
            && !toggle
            && !input
                .buttons
                .intersects(Pad::L | Pad::R | Pad::B | Pad::Y | Pad::ZL);
        input.buttons |= self.sample(active, mouse, input.c_stick_x);
    }

    fn sample(&mut self, active: bool, dx: f32, axis: f32) -> Pad {
        if !active {
            *self = Self::default();
            return Pad::empty();
        }
        // About one camera step per 20 design pixels. Limit carry after
        // a flick, and discard old motion when the player reverses.
        if dx * self.motion < 0. {
            self.motion = 0.;
        }
        self.motion = (self.motion + dx / 20.).clamp(-5., 5.);
        if let Some(button) = self.second.take() {
            return button;
        }
        let amount = if self.motion.abs() >= 1. {
            self.stick = 0.;
            let step = self.motion.signum();
            self.motion -= step;
            step
        } else if axis.abs() > 0.18 {
            if self.stick * axis < 0. {
                self.stick = 0.;
            }
            self.stick += axis.clamp(-1., 1.);
            if self.stick.abs() < 1. {
                self.second = Some(Pad::empty());
                return Pad::empty();
            }
            let step = self.stick.signum();
            self.stick -= step;
            step
        } else {
            self.stick = 0.;
            return Pad::empty();
        };
        let button = if amount > 0. { Pad::R } else { Pad::L };
        self.second = Some(button);
        button
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stick_speed_and_mouse_taps_survive_either_poll_phase() {
        for phase in 0..2 {
            for (axis, count) in [(0.02, 0), (0.5, 8), (1.0, 16)] {
                let mut l = Look::default();
                let ticks = (0..32)
                    .map(|_| l.sample(true, 0., axis))
                    .collect::<Vec<_>>();
                assert_eq!(
                    ticks
                        .iter()
                        .skip(phase)
                        .step_by(2)
                        .filter(|x| **x == Pad::R)
                        .count(),
                    count
                );
            }
        }
        let mut l = Look::default();
        assert_eq!(l.sample(true, -21., 0.), Pad::L);
        assert_eq!(l.sample(true, 0., 0.), Pad::L);
        assert_eq!(l.sample(true, 0., 0.), Pad::empty());
        assert_eq!(l.sample(true, 160., 0.), Pad::R);
        assert_eq!(l.sample(false, 0., 0.), Pad::empty());
        assert_eq!(l.sample(true, 0., 0.), Pad::empty());
    }
}
