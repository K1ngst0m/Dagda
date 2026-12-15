//! Read the action slots rebuilt by the message controller. In particular,
//! narration can forbid auto-play and some transitions hide all prompts.
use crate::game::{words, View};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
pub const COMMANDS: [(Pad, &str); 7] = [
    (Pad::L, crate::i18n::AUTO),
    (Pad::R, crate::i18n::HIDE_TEXT),
    (Pad::X, crate::i18n::FFWD),
    (Pad::A, crate::i18n::NEXT),
    (Pad::R, crate::i18n::INFO),
    (Pad::R, crate::i18n::NOTE),
    (Pad::X, crate::i18n::SKIP),
];
// Automatic tutorials have no row cursor. Y/X scroll the illustrated
// text, while the guest maps both A and B to advance.
pub const TUTORIAL: u8 = 0x80;
pub const BATTLE_TUTORIAL: u8 = 0x81;
const NOTICE: u8 = 0x82;
const REQUEST: u8 = 0x83;
const SERVICE_EXIT: u8 = 0x84;
const SERVICE_CANCEL: u8 = 0x85;
pub const SKIP: u8 = 1 << 6;
pub fn width(mask: u8) -> i32 {
    // Quest and battle results leave a narrow gap between title and Macca.
    if alternate(mask, Pad::A).is_some() {
        214
    } else if mask == 12 {
        125
    } else {
        157
    }
}
pub fn top(mask: u8) -> i32 {
    // Quest updates use the entire top line for the request title.
    if matches!(mask, 8 | NOTICE | REQUEST) || mask & 0x30 != 0 {
        656
    } else {
        6
    }
}
pub fn left(mask: u8) -> i32 {
    (if mask == 12 { 780 } else { 1260 }) - width(mask) * actions(mask).count() as i32
}
// The price persists after leaving a vendor. Use the animation state of
// the Macca window, which lives just past the balance and delta fields.
pub fn price_visible(m: &Memory) -> bool {
    m.plain_read32(0x57f590)
        .filter(|&p| p != 0)
        .and_then(|p| m.plain_read32(p.checked_add(0x8c)?))
        .is_some_and(|state| state & 0x00ff0000 != 0)
}

pub fn origin(view: View) -> (i32, i32) {
    if view.skill_change {
        (38, 7)
    } else if view.mido_line && matches!(view.mode, 14 | 15) {
        // Leave the right side for Mido. Auto disappears for a tick
        // between notices, so anchor Next and the other shared actions.
        (
            650 - width(view.mode) * actions(view.mode).count() as i32,
            6,
        )
    } else if view.price_visible || matches!(view.mode, SERVICE_EXIT | SERVICE_CANCEL) {
        // Below the association name and to the left of the two totals.
        (
            788 - width(view.mode) * actions(view.mode).count() as i32,
            68,
        )
    } else {
        (left(view.mode), top(view.mode))
    }
}
// A paired label still has one hit target. Clicks send the primary
// button, while the guest accepts either binding from the player.
pub fn alternate(mask: u8, key: Pad) -> Option<Pad> {
    let tabs = mask & 0x30 != 0;
    if key == Pad::A && (tabs || matches!(mask, REQUEST | TUTORIAL | BATTLE_TUTORIAL)) {
        Some(Pad::B)
    } else if key == Pad::R && tabs {
        Some(Pad::L)
    } else {
        None
    }
}
pub fn actions(mask: u8) -> impl Iterator<Item = (Pad, &'static str)> {
    let tutorial = matches!(mask, TUTORIAL | BATTLE_TUTORIAL);
    const SCROLL: [(Pad, &str); 3] = [
        (Pad::Y, crate::i18n::DOWN),
        (Pad::X, crate::i18n::UP),
        (Pad::A, crate::i18n::NEXT),
    ];
    [0, 1, 2, 4, 5, 6, 3].into_iter().filter_map(move |i| {
        if matches!(mask, SERVICE_EXIT | SERVICE_CANCEL) {
            match i {
                0 => Some((Pad::R, crate::i18n::HIDE_TEXT)),
                1 => Some((
                    Pad::B,
                    if mask == SERVICE_EXIT {
                        crate::i18n::EXIT
                    } else {
                        crate::i18n::CANCEL
                    },
                )),
                2 => Some((Pad::A, crate::i18n::OK)),
                _ => None,
            }
        } else if mask == NOTICE {
            (i == 0).then_some((Pad::A, crate::i18n::OK))
        } else if mask == REQUEST {
            (i == 0).then_some((Pad::A, crate::i18n::NEXT))
        } else if tutorial {
            SCROLL.get(i).copied()
        } else {
            // Movies offer Skip alone on X. In a skippable conversation X
            // stays bound to fast-forward, with Skip on B alongside Next.
            let action = if i == 6 && mask != SKIP {
                (Pad::B, crate::i18n::SKIP)
            } else {
                COMMANDS[i]
            };
            (mask & (1 << i) != 0).then_some(action)
        }
    })
}
// Saving to an SD slot has an extra message before the overwrite
// question. The slot picker still advertises Back and OK, but the
// message only accepts OK. Cancel works on the later Yes/No prompt.
pub fn storage_notice(view: View, mask: u16) -> Option<u8> {
    (view.page == crate::game::Page::Save
        && view.mode == 21
        && mask == (1 << 5 | crate::actions::CONFIRM))
        .then_some(NOTICE)
}
pub fn read(m: &Memory) -> Option<u8> {
    let root = m.plain_read32(0x57f0c8)?;
    if m.plain_read32(root.checked_add(0x10)?)? & 255 != 2 {
        return None;
    }
    decode(&words::<60>(m, root.checked_add(0x5ac)?)?)
}
fn decode(b: &[u8; 60]) -> Option<u8> {
    if b[52] != 1 || b[55] != 0 {
        return None;
    }
    let blank = [18, 0, 0x51, 0];
    // The road notice owns the entire screen while the world map is
    // still alive. Its only command is OK, in the last slot.
    if b[..20].chunks_exact(4).all(|s| s == blank) && b[20..24] == [1, 0, 1, 0] {
        return Some(NOTICE);
    }
    // The spring keeps its R/B/A strip while composing the price or
    // reporting the outcome. The reply cursor may already be allocated.
    if b[..4] == blank
        && b[4..8] == [6, 0, 0x3b, 0]
        && b[8..12] == blank
        && b[12..16] == blank
        && b[20..24] == [1, 0, 1, 0]
    {
        return match b[16..20] {
            [2, 0, 0x46, 0] => Some(SERVICE_EXIT),
            [2, 0, 0x2c, 0] => Some(SERVICE_CANCEL),
            _ => None,
        };
    }
    // Unlike a two-button request sheet, the quest stamp can only
    // advance with A. Terminal announcements also permit R to hide
    // the window, but never offer fast-forward or auto-play.
    if b[..4] == blank
        && b[8..20].chunks_exact(4).all(|s| s == blank)
        && b[20..24] == [1, 0, 0x25, 0]
    {
        return match b[4..8] {
            [6, 0, 0x3b, 0] => Some(2 | 8),
            ref slot if slot == blank => Some(8),
            _ => None,
        };
    }
    if b[8..20] == [4, 0, 0x56, 0, 3, 0, 0x55, 0, 20, 0, 0x25, 0] {
        return Some(TUTORIAL);
    }
    if b[12..16] == [3, 0, 0x24, 0] && b[20..24] == [18, 0, 0x51, 0] {
        return Some(SKIP);
    }
    // The quest screen groups both shoulder buttons into one action
    // and both face buttons into Next. Either shoulder toggles the page.
    if b[16..20] == [20, 0, 0x25, 0] {
        return match b[..4] {
            [21, 0, 0x2e, 0] => Some(8 | 16),
            [21, 0, 0x2f, 0] => Some(8 | 32),
            // A single-sheet request (e.g. Unseal the Ark) has no tab.
            [18, 0, 0x51, 0] => Some(REQUEST),
            _ => None,
        };
    }
    if b[12..16] != [3, 0, 0x42, 0] || b[20..24] != [1, 0, 0x25, 0] {
        return None;
    }
    let mut mask = 12;
    if b[16..20] == [2, 0, 0x24, 0] {
        mask |= SKIP;
    }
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
    #[test]
    fn storage_message_only_accepts_ok_despite_the_slot_picker_labels() {
        use crate::game::Page;
        let mut v = View {
            page: Page::Save,
            mode: 4,
            ..Default::default()
        };
        let keys = (1 << 5) | crate::actions::CONFIRM;
        assert_eq!(storage_notice(v, keys), None);
        v.mode = 21;
        assert_eq!(storage_notice(v, 0), None);
        let mask = storage_notice(v, keys).unwrap();
        v.page = Page::Dialogue;
        v.mode = mask;
        v.ready = true;
        v.count = 1;
        assert_eq!(
            actions(mask).collect::<Vec<_>>(),
            [(Pad::A, crate::i18n::OK)]
        );
        let (x, y) = origin(v);
        let hit = crate::controls::hit_test(v, ((x + 60) as f32, (y + 22) as f32));
        assert!(matches!(hit, Some(crate::controls::Intent::Row(0))));
        assert!(crate::controls::hit_test(v, (1006., 681.)).is_none());
        assert!(crate::controls::hit_test(v, (638., 680.)).is_none());
    }

    #[test]
    fn healing_messages_preserve_the_guest_back_action_and_hit_regions() {
        let mut b = [0; 60];
        b[52] = 1;
        for (i, c) in [0x510012u32, 0x3b0006, 0x510012, 0x510012, 0x460002, 0x10001]
            .iter()
            .enumerate()
        {
            b[i * 4..i * 4 + 4].copy_from_slice(&c.to_le_bytes());
        }
        for (code, name) in [(0x46, crate::i18n::EXIT), (0x2c, crate::i18n::CANCEL)] {
            b[18] = code;
            let mask = decode(&b).unwrap();
            assert_eq!(
                actions(mask).collect::<Vec<_>>(),
                [
                    (Pad::R, crate::i18n::HIDE_TEXT),
                    (Pad::B, name),
                    (Pad::A, crate::i18n::OK)
                ]
            );
            let v = View {
                page: crate::game::Page::Dialogue,
                mode: mask,
                count: 3,
                ready: true,
                ..Default::default()
            };
            let (x, y) = origin(v);
            assert!(x + width(mask) * 3 < 800 && y >= 60);
            for i in 0..3 {
                let hit = crate::controls::hit_test(
                    v,
                    ((x + i * width(mask) + 20) as f32, (y + 24) as f32),
                );
                assert!(matches!(hit,Some(crate::controls::Intent::Row(n)) if n==i as u8));
            }
        }
        b[18] = 0;
        assert_eq!(decode(&b), None);
    }

    use super::*;
    #[test]
    fn field_notices_exclude_walk_and_door_prompts() {
        let mut b = [0; 60];
        b[52] = 1;
        for slot in b[..20].chunks_exact_mut(4) {
            slot.copy_from_slice(&[18, 0, 0x51, 0]);
        }
        b[20..24].copy_from_slice(&[1, 0, 1, 0]);
        let mask = decode(&b).unwrap();
        assert_eq!(
            actions(mask).collect::<Vec<_>>(),
            [(Pad::A, crate::i18n::OK)]
        );
        assert_eq!(top(mask), 656);
        b[16..20].copy_from_slice(&[2, 0, 2, 0]);
        assert_eq!(decode(&b), None);
        b[16..20].copy_from_slice(&[2, 0, 0x51, 0]);
        b[8..12].copy_from_slice(&[4, 0, 0x1e, 0]);
        assert_eq!(decode(&b), None);
    }
    #[test]
    fn quest_completion_has_one_next_action_until_dismissed() {
        let mut b = [0; 60];
        b[52] = 1;
        for s in b[..20].chunks_exact_mut(4) {
            s.copy_from_slice(&[18, 0, 0x51, 0]);
        }
        b[20..24].copy_from_slice(&[1, 0, 0x25, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [(Pad::A, crate::i18n::NEXT)]
        );
        b[55] = 1;
        assert_eq!(decode(&b), None);
        b[55] = 0;
        b[4..8].copy_from_slice(&[6, 0, 0x3b, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [
                (Pad::R, crate::i18n::HIDE_TEXT),
                (Pad::A, crate::i18n::NEXT)
            ]
        );
        b[8] = 3;
        assert_eq!(decode(&b), None);
    }
    #[test]
    fn paired_buttons_only_match_grouped_actions() {
        for mode in [24, 40] {
            assert_eq!(alternate(mode, Pad::R), Some(Pad::L));
            assert_eq!(alternate(mode, Pad::A), Some(Pad::B));
            assert_eq!(actions(mode).count(), 2);
        }
        for mode in [8, NOTICE, 15, 15 | SKIP] {
            assert_eq!(alternate(mode, Pad::A), None);
            assert_eq!(alternate(mode, Pad::R), None);
        }
        for mode in [TUTORIAL, BATTLE_TUTORIAL] {
            assert_eq!(alternate(mode, Pad::A), Some(Pad::B));
            assert_eq!(alternate(mode, Pad::X), None);
        }
    }
    #[test]
    fn automatic_tutorial_uses_the_scrolling_keys_and_next() {
        let mut b = [0; 60];
        b[52] = 1;
        b[8..20].copy_from_slice(&[4, 0, 0x56, 0, 3, 0, 0x55, 0, 20, 0, 0x25, 0]);
        let mask = decode(&b).unwrap();
        assert_eq!(
            actions(mask).collect::<Vec<_>>(),
            [
                (Pad::Y, crate::i18n::DOWN),
                (Pad::X, crate::i18n::UP),
                (Pad::A, crate::i18n::NEXT)
            ]
        );
        assert_eq!(left(mask), 1260 - 3 * width(mask));
        b[16] = 2;
        assert_eq!(decode(&b), None);
    }
    #[test]
    fn quest_buttons_follow_the_current_page() {
        let mut b = [0; 60];
        b[52] = 1;
        b[..4].copy_from_slice(&[21, 0, 46, 0]);
        b[16..20].copy_from_slice(&[20, 0, 37, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [(Pad::R, crate::i18n::INFO), (Pad::A, crate::i18n::NEXT)]
        );
        b[2] = 47;
        assert_eq!(
            actions(decode(&b).unwrap()).next(),
            Some((Pad::R, crate::i18n::NOTE))
        );
        b[..4].copy_from_slice(&[18, 0, 0x51, 0]);
        let next = decode(&b).unwrap();
        assert_eq!(
            actions(next).collect::<Vec<_>>(),
            [(Pad::A, crate::i18n::NEXT)]
        );
        assert_eq!(top(next), 656);
        assert_eq!(alternate(next, Pad::A), Some(Pad::B));
        assert_eq!(alternate(next, Pad::R), None);
        b[16] = 2;
        assert_eq!(decode(&b), None);
    }
    #[test]
    fn skip_uses_the_button_of_the_live_action_slot() {
        let mut b = [0; 60];
        b[52] = 1;
        b[12..16].copy_from_slice(&[3, 0, 0x24, 0]);
        b[20..24].copy_from_slice(&[18, 0, 0x51, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [(Pad::X, crate::i18n::SKIP)]
        );
        b[12..24].copy_from_slice(&[3, 0, 0x42, 0, 2, 0, 0x24, 0, 1, 0, 0x25, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [
                (Pad::X, crate::i18n::FFWD),
                (Pad::B, crate::i18n::SKIP),
                (Pad::A, crate::i18n::NEXT)
            ]
        );
        b[16..20].copy_from_slice(&[18, 0, 0x51, 0]);
        assert_eq!(
            actions(decode(&b).unwrap()).collect::<Vec<_>>(),
            [(Pad::X, crate::i18n::FFWD), (Pad::A, crate::i18n::NEXT)]
        );
    }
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
