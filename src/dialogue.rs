//! Read the action slots rebuilt by the message controller. In particular,
//! narration can forbid auto-play and some transitions hide all prompts.
use crate::game::words;
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
pub const COMMANDS: [(Pad, &str); 4] = [
    (Pad::L, "Auto"),
    (Pad::R, "Hide text"),
    (Pad::X, "FFWD"),
    (Pad::A, "Next"),
];
pub const WIDTH: i32 = 157;
pub fn left(mask: u8) -> i32 {
    (if mask == 12 { 780 } else { 1260 }) - WIDTH * mask.count_ones() as i32
}
pub fn actions(mask: u8) -> impl Iterator<Item = (Pad, &'static str)> {
    COMMANDS
        .into_iter()
        .enumerate()
        .filter_map(move |(i, c)| (mask & (1 << i) != 0).then_some(c))
}
pub fn read(m: &Memory) -> Option<u8> {
    let root = m.plain_read32(0x57f0c8)?;
    if m.plain_read32(root.checked_add(0x10)?)? & 255 != 2 {
        return None;
    }
    decode(&words::<60>(m, root.checked_add(0x5ac)?)?)
}
fn decode(b: &[u8; 60]) -> Option<u8> {
    if b[52] != 1 || b[55] != 0 || b[12..16] != [3, 0, 0x42, 0] || b[20..24] != [1, 0, 0x25, 0] {
        return None;
    }
    let mut mask = 12;
    if b[..4] == [5, 0, 5, 0] {
        mask |= 1
    }
    if b[4..8] == [6, 0, 0x3b, 0] {
        mask |= 2
    }
    Some(mask)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narration_does_not_offer_auto() {
        let mut b = [0; 60];
        b[..24].copy_from_slice(&[
            18, 0, 81, 0, 6, 0, 59, 0, 18, 0, 81, 0, 3, 0, 66, 0, 18, 0, 81, 0, 1, 0, 37, 0,
        ]);
        assert_eq!(decode(&b), None);
        b[52] = 1;
        let mask = decode(&b).unwrap();
        assert_eq!(actions(mask).next().unwrap().0, Pad::R);
        assert_eq!(actions(mask).count(), 3);
        b[..4].copy_from_slice(&[5, 0, 5, 0]);
        assert_eq!(actions(decode(&b).unwrap()).count(), 4);
        b[55] = 1;
        assert_eq!(decode(&b), None);
    }
}
