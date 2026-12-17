//! Buttons advertised by the guest and their matching host hit regions.
use crate::game::{word, words, Page, View};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
// The help controller publishes the actual available actions. Auto is
// available before the first turn, even when there is no command cursor.
fn slots(m: &Memory) -> Option<[u8; 60]> {
    let help = m.plain_read32(0x57f0c8)?;
    words(m, help.checked_add(0x5ac)?)
}
pub fn read(m: &Memory) -> Option<u16> {
    Some(decode(&slots(m)?))
}
pub fn prompt(m: &Memory, view: View) -> Option<u16> {
    let slots = slots(m)?;
    // Before the price question opens, A still carries Summon. It can
    // advance the message, but the underlying compendium is locked.
    if view.reading_question()
        && view.mode == crate::fusion::BOOK
        && view.page == Page::List
        && slots[52] == 1
        && slots[55] == 0
        && word(&slots, 20) == 0x140001
    {
        return Some(CONFIRM);
    }
    Some(decode(&slots))
}
fn decode(slots: &[u8; 60]) -> u16 {
    if slots[52] != 1 || slots[55] != 0 {
        return 0;
    }
    let mut mask = 0;
    for (i, &(slot, code, _, _)) in COMMANDS.iter().enumerate() {
        let active = word(slots, slot * 4);
        // Zoom in and zoom out occupy the same Y slot.
        if active == code || (code == 0x70004 && active == 0x80004) {
            mask |= 1 << i;
        }
    }
    mask
}
const COMMANDS: [(usize, u32, Pad, &str); 16] = [
    (1, 0x50006, Pad::R, crate::i18n::AUTO),
    (2, 0x40004, Pad::Y, crate::i18n::ANALYZE_LABEL),
    (3, 0x30003, Pad::X, crate::i18n::EFFECTS),
    (0, 0x190005, Pad::L, crate::i18n::PROFILE),
    (1, 0x150006, Pad::R, crate::i18n::SKILL_LABEL),
    (4, 0x20002, Pad::B, crate::i18n::BACK),
    (0, 0x160005, Pad::L, crate::i18n::EQUIP),
    (2, 0x70004, Pad::Y, crate::i18n::ZOOM),
    (3, 0xb0003, Pad::X, crate::i18n::SORT),
    (5, 0x10001, Pad::A, crate::i18n::OK),
    (0, 0x50005, Pad::L, crate::i18n::AUTO),
    (1, 0x3b0006, Pad::R, crate::i18n::HIDE_TEXT),
    (3, 0x420003, Pad::X, crate::i18n::FFWD),
    (5, 0x250001, Pad::A, crate::i18n::NEXT),
    (4, 0x2c0002, Pad::B, crate::i18n::CANCEL),
    (4, 0x460002, Pad::B, crate::i18n::EXIT),
];
/// These bindings still drive the guest. Never paint their keycaps, even
/// on a remapped device or when recalling optional shortcuts. Compare the
/// action tokens before translation, not the button or its displayed text.
pub fn implicit_hint(label: &str) -> bool {
    matches!(
        label,
        crate::i18n::HIDE_TEXT | crate::i18n::OK | crate::i18n::BACK | crate::i18n::EXIT
    )
}

pub const CONFIRM: u16 = 1 << 9;
pub const NEXT: u16 = 1 << 13;

pub fn cathedral_message(mask: u16) -> Option<u8> {
    // Auto, Hide, FFWD and Next occupy adjacent bits in both tables.
    // Auto goes away for the first tick of a new line.
    match mask {
        0x3800 | 0x3c00 => Some((mask >> 10) as u8),
        _ => None,
    }
}
#[test]
fn cathedral_transitions_belong_to_the_message_not_the_commands() {
    for (mask, mode) in [(0x3800, 14), (0x3c00, 15)] {
        let group = cathedral_message(mask).unwrap();
        assert_eq!(group, mode);
        assert_eq!(crate::dialogue::actions(group).last().unwrap().0, Pad::A);
    }
    assert_eq!(cathedral_message(0xa20), None);
    assert_eq!(cathedral_message(0), None);
}

// Combat entry and the negotiation handoff briefly retain the old
// Auto / Effects / OK strip, sometimes with Back or Analyze.
pub fn transitioning(v: View) -> bool {
    if v.page != Page::Battle || v.count != 0 || !matches!(v.mode, 9 | 14..=17 | 28 | 29) {
        return false;
    }
    let base = CONFIRM | (1 << 0) | (1 << 2);
    let optional = (1 << 1) | (1 << 5);
    v.shortcuts & !optional == base
}
#[test]
fn entry_actions_do_not_hide_auto_cancel_or_a_choice() {
    let mut v = View {
        page: Page::Battle,
        mode: 14,
        shortcuts: 0x205,
        ..Default::default()
    };
    assert!(transitioning(v));
    v.shortcuts = 1 << 5;
    assert!(!transitioning(v));
    v.shortcuts = 0x227;
    v.count = 3;
    assert!(!transitioning(v));
}
// The help strip omits A for vacant party slots. Swap accepts either
// order: choose a demon first, or reserve an empty slot and open Stock.
pub fn party_confirm(view: View, source: Option<usize>, empty: bool) -> bool {
    view.page == Page::Units
        && matches!(view.mode, 4 | 26)
        && (1..4).contains(&view.row)
        && (source.is_some_and(|i| i >= 4)
            || (view.mode == 26
                && view.ready
                && view.count > 4
                && source.is_none()
                && empty
                && enabled(view, Pad::B)))
}

// Recarm can leave the entire stock toolbar in the help controller
// until the next actor. None of its buttons is live during the cast.
pub fn combat_shortcuts(view: View, mask: u16) -> u16 {
    const SWAP: u16 = 0x3b8; // Profile, Skill, Back, Zoom, Sort, OK
    const STOCK: u16 = 0x3f0; // Skill, Back, Equip, Zoom, Sort, OK
    if view.page == Page::Battle
        && view.count == 0
        && ((mask == STOCK && matches!(view.mode, 20 | 28..=32))
            || (mask == SWAP && matches!(view.mode, 16 | 17 | 26 | 28 | 29)))
    {
        return 0;
    }
    mask
}

// In the inventory the shoulder captions describe the *destination*
// tab. The controller clears them while a sort dialog owns focus.
pub fn gear_actions(m: &Memory) -> Option<u16> {
    let help = m.plain_read32(0x57f0c8)?;
    Some(decode_gear(&words(m, help.checked_add(0x5ac)?)?))
}

fn decode_gear(slots: &[u8; 60]) -> u16 {
    if slots[52] != 1 || slots[55] != 0 {
        return 0;
    }
    let tab = |index, button| {
        let code = word(slots, index);
        if code & 0xffff == button && (12..=18).contains(&(code >> 16)) {
            (code >> 16) as u16 - 11
        } else {
            0
        }
    };
    tab(0, 5)
        | (tab(4, 6) << 4)
        | (u16::from(word(slots, 8) == 0x130004) << 8)
        | (u16::from(word(slots, 12) == 0xb0003) << 9)
}

#[test]
fn gear_tabs_come_from_the_live_button_bar() {
    let mut slots = [0u8; 60];
    for (i, v) in [0x120005u32, 0xd0006, 0x130004, 0xb0003].iter().enumerate() {
        slots[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    assert_eq!(decode_gear(&slots), 0);
    slots[52] = 1;
    assert_eq!(decode_gear(&slots), 0x327);
    slots[..16].fill(0);
    assert_eq!(decode_gear(&slots), 0);
}

fn tab_name(id: u16) -> &'static str {
    use crate::i18n::*;
    match id & 15 {
        1 => GEAR_SWORD,
        2 => GUN,
        3 => GEAR_BULLET,
        4 => GEAR_HEAD,
        5 => GEAR_BODY,
        6 => LEGS,
        7 => GEAR_ACCESSORY,
        8 => ALL,
        9 => WEAPON,
        10 => ARMOR,
        11 => ITEMS,
        _ => "",
    }
}

// As in the equipment menu, the low two nibbles are the destinations of
// L and R. Sell uses four different category codes. Items has no tabs.
pub fn shop_actions(m: &Memory) -> Option<u16> {
    let help = m.plain_read32(0x57f0c8)?;
    Some(decode_shop(&words(m, help.checked_add(0x5ac)?)?))
}

fn decode_shop(slots: &[u8; 60]) -> u16 {
    if slots[52] != 1 || slots[55] != 0 {
        return 0;
    }
    let sale = |offset, key| {
        let code = word(slots, offset);
        if code & 0xffff == key && (0x36..=0x39).contains(&(code >> 16)) {
            (code >> 16) as u16 - 0x36 + 8
        } else {
            0
        }
    };
    decode_gear(slots) | sale(0, 5) | (sale(4, 6) << 4) | (decode(slots) & 0x3c00)
}

pub fn shop_keys(view: View) -> impl Iterator<Item = (i32, i32, i32, Pad, &'static str)> {
    let m = view.shortcuts;
    let keys = [
        (m & 0x400 != 0, Pad::L, crate::i18n::AUTO),
        (m & 0x800 != 0, Pad::R, crate::i18n::HIDE_TEXT),
        (m & 0x1000 != 0, Pad::X, crate::i18n::FFWD),
        (m & 15 != 0, Pad::L, tab_name(m)),
        (m & 0xf0 != 0, Pad::R, tab_name(m >> 4)),
        (m & 0x100 != 0, Pad::Y, crate::i18n::CURRENT),
        (m & 0x200 != 0, Pad::X, crate::i18n::SORT),
    ];
    let count = keys.iter().filter(|k| k.0).count() as i32;
    let w = if count > 3 { 152 } else { 162 };
    let center = if crate::shop::fitting(view.mode) {
        780
    } else {
        565
    };
    let left = center - count * w / 2;
    let top = crate::shop::bar_top(view.mode) + 14;
    keys.into_iter()
        .filter(|k| k.0)
        .enumerate()
        .map(move |(i, (_, key, label))| {
            if crate::shop::stock(view.mode) && label == crate::i18n::SORT {
                (crate::controls::MARKET_STOCK.0 + 110, 126, 120, key, label)
            } else {
                (left + i as i32 * w, top, w, key, label)
            }
        })
}

#[test]
fn three_shop_controllers_and_their_receipt_use_distinct_commands() {
    for (codes, expected) in [
        (
            [0x510012u32, 0x3b0006, 0x510012, 0xb0003, 0x20002, 0x10001],
            0xa00,
        ),
        (
            [0x120005, 0x100006, 0x130004, 0xb0003, 0x20002, 0x10001],
            0x357,
        ),
        (
            [0x390005, 0x370006, 0x510012, 0xb0003, 0x20002, 0x10001],
            0x29b,
        ),
        (
            [0x50005, 0x3b0006, 0x510012, 0x420003, 0x510012, 0x250001],
            0x3c00,
        ),
    ] {
        let mut slots = [0u8; 60];
        for (slot, code) in slots.chunks_exact_mut(4).zip(codes) {
            slot.copy_from_slice(&code.to_le_bytes());
        }
        assert_eq!(decode_shop(&slots), 0);
        slots[52] = 1;
        assert_eq!(decode_shop(&slots), expected);
    }
}

pub fn camp_keys(v: View) -> impl Iterator<Item = (i32, i32, i32, Pad, &'static str)> {
    let camp = v.page == Page::Camp && !matches!(v.mode, 8 | 10 | 11);
    let camp_y = if crate::controls::camp_sidebar(v) {
        crate::controls::PARTY_COMMAND_TOP + 112
    } else {
        602
    };
    let results = v.page == Page::List && matches!(v.mode, 108 | crate::fusion::COMPACT);
    let combine = v.page == Page::List && matches!(v.mode, 109 | crate::fusion::RECIPE);
    let cast = v.page == Page::List && v.mode == 2;
    let gear = v.page == Page::List && crate::inventory::gear_page(v.mode);
    let left = tab_name(v.shortcuts);
    let right = tab_name(v.shortcuts >> 4);
    [
        (gear && !left.is_empty(), 648, 19, 145, Pad::L, left),
        (gear && !right.is_empty(), 796, 19, 145, Pad::R, right),
        (
            gear && v.shortcuts & 0x100 != 0,
            944,
            19,
            168,
            Pad::Y,
            crate::i18n::CURRENT,
        ),
        (
            gear && v.shortcuts & 0x200 != 0,
            1115,
            19,
            138,
            Pad::X,
            crate::i18n::SORT,
        ),
        (
            v.page == Page::List
                && v.choice.is_none()
                && matches!(v.mode, 3 | crate::camp::APP)
                && enabled(v, Pad::X),
            230,
            503,
            147,
            Pad::X,
            crate::i18n::SORT,
        ),
        (
            camp && enabled(v, Pad::Y),
            860,
            camp_y,
            183,
            Pad::Y,
            crate::i18n::ZOOM,
        ),
        (
            camp && enabled(v, Pad::X),
            1047,
            camp_y,
            187,
            Pad::X,
            crate::i18n::SORT,
        ),
        (cast, 35, 282, 128, Pad::L, crate::i18n::USER),
        (cast, 170, 282, 128, Pad::R, crate::i18n::USER),
        (
            cast && enabled(v, Pad::X),
            305,
            282,
            128,
            Pad::X,
            crate::i18n::SORT,
        ),
        (results, 36, 653, 201, Pad::R, crate::i18n::HIDE_TEXT),
        (results, 241, 653, 176, Pad::Y, crate::i18n::SWITCH),
        (results, 421, 653, 152, Pad::X, crate::i18n::SORT),
        (combine, 36, 653, 173, Pad::L, crate::i18n::PROFILE),
        (combine, 212, 653, 160, Pad::R, crate::i18n::SKILL_LABEL),
        (
            combine && v.mode == 109,
            376,
            653,
            153,
            Pad::X,
            crate::i18n::SORT,
        ),
        (
            v.page == Page::List
                && v.ready
                && matches!(v.mode, crate::fusion::INHERIT | crate::fusion::PARENTS),
            40,
            282,
            192,
            Pad::X,
            crate::i18n::RECOMMENDATIONS,
        ),
    ]
    .into_iter()
    .filter_map(move |(ok, x, y, w, k, name)| {
        (ok && v.choice.is_none()).then_some((x, y, w, k, name))
    })
}
pub const KEY_WIDTH: i32 = 150;
pub const CARD_HEIGHT: i32 = 86;
pub const PARTNER_HEIGHT: i32 = 58;
pub const PARTY_TOP: i32 = 26;
pub fn command_keys_y(v: View) -> i32 {
    506 - v.battle_lift()
}
pub fn command_menu(v: View) -> bool {
    v.page == Page::Battle
        && v.mode == 1
        && v.choice.is_none()
        && !speaking(v)
        && v.count != 0
        && !assist_strip(v)
}
pub fn key_width(v: View) -> i32 {
    if command_menu(v) {
        124
    } else if v.page == Page::Units && v.mode == 2 && v.swap_sheet {
        (crate::controls::PICKER_WIDTH + 1) / 4
    } else {
        KEY_WIDTH
    }
}
pub fn enabled(v: View, key: Pad) -> bool {
    COMMANDS
        .iter()
        .enumerate()
        .any(|(i, (_, _, k, _))| v.shortcuts & (1 << i) != 0 && *k == key)
}
pub fn choice_buttons(v: View) -> impl Iterator<Item = (Pad, &'static str)> + Clone {
    // Hide text, Back or Cancel, and OK are independently enabled.
    // The revival choice keeps the Next caption on A even after the
    // answer cursor activates. Pending dialogue still owns its own Next.
    let accept = if v.ready && v.choice.is_some() && v.shortcuts & NEXT != 0 {
        13
    } else {
        9
    };
    [11, 5, 14, 15, accept].into_iter().filter_map(move |i| {
        let (_, _, k, label) = COMMANDS[i];
        (v.shortcuts & (1 << i) != 0).then_some((k, label))
    })
}
pub fn speaking(v: View) -> bool {
    // Mode 29 is also used while executing ordinary skills. Enter the
    // compact dialogue layout only when the message buttons are present.
    v.page == Page::Battle
        && (v.shortcuts & 0x3c00 != 0 || v.choice.is_some() && matches!(v.mode, 15 | 29))
}
/// A horde greets the party in speech bubbles across the top of the
/// battlefield. Its Hide text / FFWD / OK strip differs from the Next
/// prompt over a boss's caption, even though both use mode 15.
pub fn speech_y(v: View) -> i32 {
    const BUBBLES: u16 = (1 << 11) | (1 << 12) | CONFIRM;
    if v.mode == 15 && v.choice.is_none() && v.shortcuts == BUBBLES {
        658
    } else {
        7
    }
}
// With the Assist gauge full, all partners take the stage. The normal
// command strip can linger briefly before Auto is the only live button.
pub fn assist_strip(v: View) -> bool {
    v.page == Page::Battle && v.full_assist && v.choice.is_none() && v.shortcuts <= 1
}
pub fn actions(v: View) -> impl Iterator<Item = (i32, i32, Pad, &'static str)> {
    let units = v.page == Page::Units;
    let talking = speaking(v);
    // Auto replaces R with a lone B through attacks and turn changes.
    // The same slot means Back when a command menu owns the cursor.
    let stop_auto = v.page == Page::Battle
        && v.count == 0
        && v.choice.is_none()
        && matches!(v.mode, 14 | 15 | 30 | 32 | 40)
        && v.shortcuts == 1 << 5;
    const TALK: &[usize] = &[10, 11, 12, 13, 14, 9];
    const NORMAL: &[usize] = &[0, 1, 2, 3, 6, 4, 7, 8, 5, 9];
    let indices = if talking { TALK } else { NORMAL };
    // Mido's placement instructions use the bottom of the scene.
    let placing = units && v.mode == crate::fusion::combat::PLACE;
    let upper = talking || assist_strip(v) || placing;
    let skills = v.page == Page::Battle && v.mode == 8 && !talking;
    let base = if v.target_strip {
        // Leave the enemy nameplate and line clear below the battlefield.
        448
    } else if v.short_skills() {
        25
    } else if upper || skills {
        1258 - KEY_WIDTH
            * indices
                .iter()
                .filter(|&&i| v.shortcuts & (1 << i) != 0)
                .count() as i32
    } else if units && v.swap_sheet {
        crate::controls::PARTY_X
    } else if units {
        612
    } else {
        match v.mode {
            6 => 415,
            2 => 485,
            _ => 25,
        }
    };
    let y = if v.target_strip {
        12
    } else if talking && v.mode == 29 {
        if v.choice.is_some() {
            501
        } else {
            652
        }
    } else if v.short_skills() {
        command_keys_y(v)
    } else if v.skill_grid() {
        516 - v.battle_lift()
    } else if upper {
        speech_y(v)
    } else if units && v.swap_sheet {
        crate::controls::PICKER_HELP + 5
    } else if units {
        568
    } else if v.mode == 2 {
        // Effects leaves a gap between the enemy and party tables.
        // The last row of the party table extends to the bottom edge.
        369
    } else if v.mode == 6 {
        660
    } else if v.mode == 29 && v.horizontal_party {
        // An attack can show its name followed by a resistance message
        // at the bottom. The horizontal party layout frees the upper left.
        7
    } else if v.mode == 29 && v.count == 0 {
        // Ally effects keep the vertical portraits on the left.
        653
    } else if v.count == 0 {
        // Leave space for the partner and hit feedback before
        // the first command. Keep the lower strip clear for battle text.
        524
    } else if command_menu(v) {
        command_keys_y(v)
    } else {
        559
    };
    indices
        .iter()
        .copied()
        .filter_map(move |i| {
            let (_, _, key, label) = COMMANDS[i];
            let label = if stop_auto {
                crate::i18n::STOP_AUTO
            } else {
                label
            };
            let inline = command_menu(v)
                || skills
                || placing
                || talking
                || v.page == Page::Battle && (v.mode == 19 || v.count == 0 || v.partner_line)
                || key != Pad::A && (key != Pad::B || (!units && (v.count == 0 || v.mode == 6)));
            (v.shortcuts & (1 << i) != 0 && inline).then_some((key, label))
        })
        .enumerate()
        .map(move |(i, (k, label))| (base + i as i32 * key_width(v), y, k, label))
}

#[cfg(test)]
mod tests {
    #[test]
    fn auto_cancel_tracks_the_live_b_button_during_both_turns() {
        use super::*;
        use crate::controls::{hit_test, Intent};
        let mut v = View {
            page: Page::Battle,
            ready: true,
            shortcuts: 1 << 5,
            ..Default::default()
        };
        for mode in [14, 15, 30, 32, 40] {
            v.mode = mode;
            let (x, y, pad, label) = actions(v).next().unwrap();
            assert_eq!((pad, label), (Pad::B, crate::i18n::STOP_AUTO));
            assert!(matches!(
                hit_test(v, ((x + 52) as f32, (y + 22) as f32)),
                Some(Intent::Shortcut(Pad::B))
            ));
        }
        v.mode = 6;
        assert_eq!(actions(v).next().unwrap().3, crate::i18n::BACK);
        v.mode = 30;
        v.shortcuts = 1;
        assert_eq!(actions(v).next().unwrap().3, crate::i18n::AUTO);
    }

    #[test]
    fn swap_accepts_an_empty_party_slot_in_either_order() {
        use super::*;
        let mut v = View {
            page: Page::Units,
            mode: 26,
            count: 16,
            row: 2,
            ready: true,
            shortcuts: 0x1a0,
            ..Default::default()
        };
        assert!(!enabled(v, Pad::A));
        assert!(party_confirm(v, None, true));
        assert!(party_confirm(v, Some(4), true));
        assert!(!party_confirm(v, None, false));
        for row in [0, 4, 12] {
            v.row = row;
            assert!(!party_confirm(v, None, true));
        }
        v.row = 2;
        v.mode = 2;
        assert!(!party_confirm(v, None, true));
        v.mode = 26;
        v.shortcuts = 0;
        assert!(!party_confirm(v, None, true));
    }

    #[test]
    fn retiring_the_stock_toolbar_clears_cast_clicks_but_keeps_auto_and_dialogue() {
        use super::*;
        use crate::controls::hit_test;
        let mut v = View {
            page: Page::Units,
            mode: 26,
            count: 12,
            ready: true,
            ..Default::default()
        };
        assert_eq!(combat_shortcuts(v, 0x3b8), 0x3b8);
        assert_eq!(combat_shortcuts(v, 0x3f0), 0x3f0);
        v.page = Page::Battle;
        v.count = 0;
        for mode in [16, 17, 26, 28, 29] {
            v.mode = mode;
            assert_eq!(combat_shortcuts(v, 0x3b8), 0);
        }
        for mode in [20, 28, 29, 30, 31, 32] {
            v.mode = mode;
            v.shortcuts = combat_shortcuts(v, 0x3f0);
            assert_eq!(actions(v).count(), 0);
            for x in [60., 210., 360., 510., 660., 810., 1150.] {
                assert!(hit_test(v, (x, 670.)).is_none());
            }
            assert_eq!(combat_shortcuts(v, 1), 1);
            assert_eq!(combat_shortcuts(v, 0x227), 0x227);
            assert_eq!(combat_shortcuts(v, NEXT), NEXT);
        }
    }

    #[test]
    fn horde_greeting_moves_the_party_and_clicks_below_the_bubbles() {
        use crate::controls::{hit_test, Intent};
        use crate::game::{Page, View};
        use zakuro_core::services::hid::PadState as Pad;
        let mut v = View {
            page: Page::Battle,
            mode: 15,
            ready: true,
            shortcuts: 0x1a00,
            ..Default::default()
        };
        let buttons: Vec<_> = super::actions(v).collect();
        assert_eq!(buttons.len(), 3);
        assert!(buttons[0].0 > 22 + 5 * 125);
        for (x, y, key, _) in buttons {
            assert_eq!(y, super::speech_y(v));
            assert!(y > 600 && y + 52 < 720);
            let px = (x + 12) as f32;
            assert!(hit_test(v, (px, 30.)).is_none());
            let hit = hit_test(v, (px, (y + 22) as f32));
            if key == Pad::A {
                assert!(matches!(hit, Some(Intent::Confirm)));
            } else {
                assert!(matches!(hit, Some(Intent::Shortcut(k)) if k == key));
            }
        }
        v.shortcuts = 0x3c00;
        assert!(super::actions(v).all(|(_, y, _, _)| y == 7));
        v.shortcuts = 0x1a00;
        v.choice = Some(0);
        assert_eq!(super::speech_y(v), 7);
    }

    #[test]
    fn partner_assist_moves_auto_and_its_hitbox_clear_of_the_cast() {
        use crate::controls::{hit_test, Intent};
        use crate::game::{Page, View};
        use zakuro_core::services::hid::PadState as Pad;
        let mut v = View {
            page: Page::Battle,
            mode: 32,
            full_assist: true,
            ready: true,
            shortcuts: 1,
            ..Default::default()
        };
        let (x, y, key, _) = super::actions(v).next().unwrap();
        assert!(x > 22 + 5 * 125 && y == 7 && key == Pad::R);
        assert!(matches!(
            hit_test(v, ((x + 75) as f32, 30.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(hit_test(v, (100., 546.)).is_none());
        v.shortcuts = 551;
        assert!(!super::assist_strip(v));
        v.shortcuts = 1;
        v.full_assist = false;
        assert!(!super::assist_strip(v));
    }

    #[test]
    fn ally_casts_keep_the_strip_below_the_skill_name() {
        use crate::controls::{hit_test, Intent};
        use crate::game::{Page, View};
        let v = View {
            page: Page::Battle,
            mode: 29,
            shortcuts: 0x227,
            ready: true,
            ..Default::default()
        };
        let buttons: Vec<_> = super::actions(v).collect();
        assert_eq!(buttons.len(), 5);
        for (x, y, key, _) in buttons {
            assert!(y > 635 && y + 47 <= 720);
            let px = (x + 20) as f32;
            assert!(hit_test(v, (px, 545.)).is_none());
            let intent = hit_test(v, (px, (y + 18) as f32));
            if key == zakuro_core::services::hid::PadState::A {
                assert!(matches!(intent, Some(Intent::Confirm)));
            } else {
                assert!(matches!(intent, Some(Intent::Shortcut(k)) if k == key));
            }
        }
    }

    #[test]
    fn enemy_casts_leave_the_resistance_caption_and_skill_name_clear() {
        use crate::controls::{hit_test, Intent};
        use crate::game::{Page, View};
        use zakuro_core::services::hid::PadState as Pad;
        let v = View {
            page: Page::Battle,
            mode: 29,
            horizontal_party: true,
            shortcuts: 0x227,
            ready: true,
            ..Default::default()
        };
        let buttons: Vec<_> = super::actions(v).collect();
        assert_eq!(buttons.len(), 5);
        for (x, y, key, _) in buttons {
            assert!(x >= 0 && x + super::KEY_WIDTH < 900 && y + 47 < 60);
            let px = (x + 20) as f32;
            assert!(hit_test(v, (px, 545.)).is_none());
            assert!(hit_test(v, (px, 671.)).is_none());
            let intent = hit_test(v, (px, (y + 18) as f32));
            if key == Pad::A {
                assert!(matches!(intent, Some(Intent::Confirm)));
            } else {
                assert!(matches!(intent, Some(Intent::Shortcut(k)) if k == key));
            }
        }
    }

    #[test]
    fn spell_execution_is_not_negotiation() {
        use crate::game::{Page, View};
        let mut v = View {
            page: Page::Battle,
            mode: 29,
            ..Default::default()
        };
        assert!(!super::speaking(v));
        v.mode = 15;
        v.choice = Some(0);
        v.shortcuts = (1 << 11) | (1 << 14) | (1 << 9);
        assert!(super::speaking(v));
        assert_eq!(
            super::actions(v)
                .map(|(_, _, _, name)| name)
                .collect::<Vec<_>>(),
            [crate::i18n::HIDE_TEXT, crate::i18n::CANCEL, crate::i18n::OK]
        );
    }
    #[test]
    fn opening_commands_clear_the_partner_and_include_confirm() {
        use crate::controls::{hit_test, Intent};
        use crate::game::{Page, View};
        use zakuro_core::services::hid::PadState as Pad;
        let v = View {
            page: Page::Battle,
            mode: 14,
            shortcuts: 7 | super::CONFIRM,
            ready: true,
            ..Default::default()
        };
        let keys: Vec<_> = super::actions(v).collect();
        assert_eq!(keys.len(), 4);
        for (x, y, key, _) in keys {
            assert!(y > 512 && y + 47 < 600);
            let hit = hit_test(v, ((x + 75) as f32, (y + 22) as f32));
            if key == Pad::A {
                assert!(matches!(hit, Some(Intent::Confirm)));
            } else {
                assert!(matches!(hit, Some(Intent::Shortcut(k)) if k == key));
            }
        }
        assert!(hit_test(v, (60., 480.)).is_none());
        let picker = View {
            count: 6,
            mode: 8,
            ..v
        };
        let buttons: Vec<_> = super::actions(picker).collect();
        assert_eq!(buttons.len(), 4);
        assert!(buttons
            .iter()
            .all(|&(x, y, _, _)| x >= 622 && y >= 480 && y + 47 < 580));
        assert!(matches!(
            hit_test(picker, (1170., 535.)),
            Some(Intent::Confirm)
        ));
    }
    #[test]
    fn action_slots_follow_ambush_auto_and_analyze() {
        let mut b = [0u8; 60];
        b[52] = 1;
        b[4..8].copy_from_slice(&[6, 0, 5, 0]);
        assert_eq!(super::decode(&b), 1);
        b[4..8].fill(0);
        b[16..20].copy_from_slice(&[2, 0, 2, 0]);
        assert_eq!(super::decode(&b), 32);
        b[..8].copy_from_slice(&[5, 0, 25, 0, 6, 0, 21, 0]);
        assert_eq!(super::decode(&b), 56);
        b[55] = 1;
        assert_eq!(super::decode(&b), 0);
    }
}
