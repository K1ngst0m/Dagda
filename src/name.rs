//! The phone uses its own 15 x 6 keyboard. It is independent of the system
//! keyboard applet. The guest owns the selection, buffer and confirmation.
use crate::{
    data::{half, text},
    game::{word, words},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Form {
    pub keys: Vec<String>,
    pub phase: u8,
    pub slot: u8,
    pub current: String,
    pub row: u8,
}
impl Form {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = m.plain_read32(0x588110)?;
        let form = words::<0x288>(m, p)?;
        if form[12] != 0 || form[13] != 1 || form[16] != 0 {
            return None;
        }
        let x = word(&form, 0x20);
        let y = word(&form, 0x24);
        let phase = form[0x11];
        if x >= 15 || y > 6 || phase > 11 || form[0x32] > 8 {
            return None;
        }
        let tab = word(&form, 0x20c + 0x58);
        let row = if form[0x270] != 0 || y == 6 {
            90 + tab.min(3) as u8
        } else {
            (15 * y + x) as u8
        };
        let codes = words::<180>(m, 0x532b5c)?;
        let mut keys = (0..90)
            .map(|i| text(&m.text_codec, &half(&codes, 2 * i).to_be_bytes()))
            .collect::<Vec<_>>();
        keys.extend([
            crate::i18n::SPACE.into(),
            crate::i18n::BACK.into(),
            crate::i18n::NEXT.into(),
            crate::i18n::ENTER.into(),
        ]);
        Some(Self {
            keys,
            phase,
            row,
            current: text(&m.text_codec, &form[0xc0..0xd0]),
            slot: form[0x32],
        })
    }
    pub fn key(&self, c: char) -> Option<u8> {
        match c {
            ' ' => Some(90),
            '\n' => Some(93),
            _ => self
                .keys
                .iter()
                .take(90)
                .position(|key| key.chars().eq([c]))
                .map(|i| i as u8),
        }
    }
}
pub fn button(old: u8, new: u8) -> Pad {
    if old >= 90 && new >= 90 {
        let delta = (new + 4 - old) % 4;
        if delta == 3 {
            Pad::LEFT
        } else {
            Pad::RIGHT
        }
    } else if old / 15 != new / 15 {
        let delta = (new / 15 + 7 - old / 15) % 7;
        if delta <= 3 {
            Pad::DOWN
        } else {
            Pad::UP
        }
    } else {
        let delta = (new % 15 + 15 - old % 15) % 15;
        if delta <= 7 {
            Pad::RIGHT
        } else {
            Pad::LEFT
        }
    }
}
pub fn rect(i: u8) -> (i32, i32, i32, i32) {
    let i = i32::from(i);
    if i < 90 {
        (
            159 + (i % 15) * 63 + (i % 15) / 5 * 10,
            358 + (i / 15) * 44,
            61,
            42,
        )
    } else {
        (416 + (i - 90) * 174, 633, 171, 58)
    }
}
pub fn hit(x: f32, y: f32) -> Option<u8> {
    (0..94).find(|&i| {
        let (l, t, w, h) = rect(i);
        (l as f32..(l + w) as f32).contains(&x) && (t as f32..(t + h) as f32).contains(&y)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_hits_all_cells() {
        for i in 0..94 {
            let (l, t, w, h) = rect(i);
            assert_eq!(hit((l + w / 2) as f32, (t + h / 2) as f32), Some(i));
        }
        assert_eq!(button(90, 93), Pad::LEFT);
    }
}
