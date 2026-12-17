use crate::{
    data::{half, table, text},
    game::{word, words},
};
use serde::Serialize;
use zakuro_core::memory::Memory;

#[derive(Debug, Serialize, Clone, PartialEq, Eq, Default)]
pub struct Player {
    pub name: String,
    pub level: u16,
    pub hp: u16,
    pub max_hp: u16,
    pub mp: u16,
    pub max_mp: u16,
    pub money: u32,
}
pub fn player(m: &Memory) -> Option<Player> {
    let data = words::<0xf4>(m, m.plain_read32(0x57f69c)?)?;
    let s = &data[0x90..];
    let p = Player {
        name: text(&m.text_codec, &s[0x4c..0x5e]),
        level: half(s, 0x62),
        hp: half(s, 0x2a),
        max_hp: half(s, 0x1c),
        mp: half(s, 0x2c),
        max_mp: half(s, 0x1e),
        money: word(&data, 0x8c),
    };
    (p.level > 0 && p.level <= 999 && p.max_hp > 0).then_some(p)
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Command {
    pub notice: bool,
    pub dim: bool,
    pub id: u8,
    pub help: String,
}
impl Command {
    pub fn label(&self) -> &str {
        match self.id {
            1 => crate::i18n::SKILL_LABEL,
            2 => crate::i18n::ITEM_LABEL,
            3 => crate::i18n::PARTY,
            4 => crate::i18n::PARTNER,
            6 => crate::i18n::QUESTS,
            67 => crate::i18n::DATABASE,
            7 => crate::i18n::CATHEDRAL_OF_SHADOWS,
            8 => crate::i18n::SYSTEM,
            9 => crate::i18n::USE_SKILLS,
            11 => crate::i18n::ITEMS,
            12 => crate::i18n::EQUIPMENT,
            13 => crate::i18n::RELICS,
            14 => crate::i18n::KEY_ITEMS,
            26 | 50 => crate::i18n::STATUS_LABEL,
            15 => crate::i18n::SUMMON,
            17 => crate::i18n::TALK_LABEL,
            68 => crate::i18n::SKILL_ORDER,
            18 => crate::i18n::DISMISS,
            19 | 72 => crate::i18n::WEAPON,
            20 | 73 => crate::i18n::GUN,
            21 | 74 => crate::i18n::AMMO,
            22 | 75 => crate::i18n::HEADGEAR,
            23 | 76 => crate::i18n::ARMOR,
            24 | 77 => crate::i18n::LEGS,
            25 | 78 => crate::i18n::ACCESSORY,
            29 => crate::i18n::MAIN_QUESTS,
            30 => crate::i18n::CHALLENGE_QUESTS,
            27 => crate::i18n::DEMON_DATA,
            66 => crate::i18n::NOTES,
            69 => crate::i18n::INBOX,
            43 => crate::i18n::RECORDS,
            70 => crate::i18n::TUTORIALS,
            35 => crate::i18n::FUSION,
            36 => crate::i18n::COMPENDIUM,
            49 => crate::i18n::MIDO,
            39 => crate::i18n::SAVE,
            40 => crate::i18n::LOAD,
            28 => crate::i18n::HUNTER_APPS,
            51 => "DDS",
            71 => crate::i18n::SOUND,
            41 => crate::i18n::DIFFICULTY,
            44 => crate::i18n::FUSION_SEARCH,
            65 => crate::i18n::BASIC_FUSION,
            45 => crate::i18n::SPECIAL_FUSION,
            46 => crate::i18n::VIEW,
            47 => crate::i18n::REGISTER,
            52 => crate::i18n::STREETPASS,
            53 => crate::i18n::INTERNET,
            54 => crate::i18n::EDIT_CARD,
            55 => crate::i18n::RECEIVED_CARDS,
            56 => crate::i18n::RANKINGS,
            57 => crate::i18n::STREETPASS_SETTINGS,
            58 => crate::i18n::BACKGROUND,
            59 => crate::i18n::TITLE,
            60 => crate::i18n::NAME,
            61 => crate::i18n::EQUIPMENT,
            62 => crate::i18n::POSE,
            63 => crate::i18n::DEMON,
            64 => crate::i18n::MESSAGE,
            _ => &self.help,
        }
    }
}
#[derive(Debug, Serialize, PartialEq, Eq, Default)]
pub struct Camp {
    pub state: u32,
    pub group: u8,
    pub row: u8,
    pub entries: Vec<Command>,
    pub selected_unit: u8,
    pub open: bool,
    pub equipment: Vec<crate::inventory::Entry>,
    pub pairs: Vec<crate::fusion::Pair>,
    pub fusion_limit: Option<u16>,
    pub fusion: Option<crate::fusion::Selection>,
}

impl Camp {
    pub fn party_sheet(&self) -> bool {
        self.group == 4 && matches!(self.state, 23 | 27 | 76)
    }
}

pub(crate) fn bit(m: &Memory, base: u32, index: u16) -> bool {
    let offset = index as u32 / 32 * 4;
    index == 0
        || base
            .checked_add(offset)
            .and_then(|p| m.plain_read32(p))
            .is_some_and(|v| v & (1 << (index % 32)) != 0)
}
// The command controller owns the notice flags, including those which
// apply to a child command and its parent. USA v2, 0x26e8b8.
fn notice(id: u8, flags: &[u8; 8], story: impl Fn(u16) -> bool) -> bool {
    match id {
        3 | 17 => flags[4] != 0,
        6 => flags[0] != 0 || flags[1] != 0,
        67 => flags[2] != 0 || flags[3] != 0,
        28 => flags[5] != 0,
        29 => flags[0] != 0,
        30 => flags[1] != 0,
        66 => flags[2] != 0,
        69 => flags[3] != 0,
        59 => flags[6] != 0,
        8 if flags[5] != 0 => true,
        8 | 51 => story(0x464) && story(0x4ca),
        56 => story(0x45b) && story(0x4c7),
        _ => false,
    }
}
#[test]
fn camp_notices_propagate_to_parents_and_follow_story_flags() {
    let commands = [1, 2, 3, 4, 6, 67, 7, 8];
    let shown = |flags| {
        commands
            .into_iter()
            .filter(|&id| notice(id, &flags, |_| false))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown([1, 0, 0, 0, 0, 1, 0, 0]), [6, 8]);
    assert_eq!(shown([1, 1, 1, 1, 1, 1, 0, 0]), [3, 6, 67, 8]);
    assert!(!notice(51, &[0; 8], |n| n == 0x464));
    assert!(notice(51, &[0; 8], |n| matches!(n, 0x464 | 0x4ca)));
    assert!(!notice(56, &[0; 8], |n| matches!(n, 0x464 | 0x4ca)));
}
// Camp builds all three inventory grids when opened. An empty grid
// rejects A without creating a list task or a separate message.
fn empty_bag(m: &Memory, camp: u32, command: u8) -> bool {
    let grid = match command {
        11 => 0,
        13 => 1,
        14 => 2,
        _ => return false,
    };
    camp.checked_add(0xc0 + 100 * grid + 0x1c)
        .and_then(|a| m.plain_read32(a))
        == Some(0)
}
pub fn camp(m: &Memory) -> Option<Camp> {
    let ptr = m.plain_read32(0x57f108)?;
    let root = words::<0xc0>(m, ptr)?;
    let flags = words::<8>(m, ptr.checked_add(0x32b0)?)?;
    let group = root[0xa4];
    let state = word(&root, 0x1c);
    let row = word(&root, 0x88);
    let count = word(&root, 0x78);
    let save = m.plain_read32(0x57f69c)?;
    if save == 0 || save > 0x40000000 || group > 14 {
        return None;
    }
    let t = table(m, 0x15, 0)?;
    if t.stride != 100 {
        return None;
    }
    let entries = (0..t.count.min(256))
        .filter_map(|i| {
            let data = words::<100>(m, t.base + i * 100)?;
            if data[1] != group
                || data[0] == 0
                || !bit(m, save + 0x5558, half(&data, 0x56))
                || !bit(m, save + 0x2d68, half(&data, 0x58))
            {
                return None;
            }
            Some(Command {
                // Disabled commands keep their position (0x217f14).
                dim: empty_bag(m, ptr, data[0])
                    || (0..5).any(|n| {
                        let flag = half(&data, 0x5a + 2 * n);
                        flag != 0 && bit(m, save + 0x5558, flag)
                    }),
                notice: notice(data[0], &flags, |n| bit(m, save + 0x5558, n)),
                id: data[0],
                help: text(&m.text_codec, &data[4..86]),
            })
        })
        .collect::<Vec<_>>();
    let open = state == 6
        && root[0x3d] == 0
        && root[0xb9] == 3
        && row < count
        && count as usize == entries.len();
    Some(Camp {
        equipment: if matches!(group, 5 | 14) {
            crate::inventory::equipment(m).unwrap_or_default()
        } else {
            vec![]
        },
        fusion: if state == 32 && group == 10 {
            crate::fusion::selection(m)
        } else {
            None
        },
        fusion_limit: matches!(group, 8 | 10 | 11)
            .then(|| crate::fusion::limit(m))
            .flatten(),
        pairs: if matches!(group, 8 | 10 | 11) {
            crate::fusion::recommendations(m)
        } else {
            vec![]
        },
        state,
        group,
        row: row as u8,
        entries,
        selected_unit: root[0xb9],
        open,
    })
}

#[derive(Debug, Serialize, PartialEq, Eq, Default)]
pub struct Choice {
    pub lines: Vec<String>,
    pub row: u8,
    pub interactive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speech: Option<Speech>,
}

#[derive(Debug, Serialize, PartialEq, Eq, Default)]
pub struct Speech {
    pub rows: u8,
    pub dots: [u8; 3],
}

// The guest advances the three dots on the same clock as the actors on the
// upper display. Each starts three ticks after the previous one.
fn speech_dots(clock: u32) -> [u8; 3] {
    std::array::from_fn(|i| match clock.saturating_sub(i as u32 * 3) % 29 {
        n @ 0..=1 => (n * 255 / 2) as u8,
        2..=10 => 255,
        n @ 11..=15 => ((16 - n) * 51) as u8,
        _ => 0,
    })
}

// USA v2 0x151fa8 maps displayed rows to actors. 0x1691a8 also checks
// pending dialogue on that actor after the persistent flag has cleared.
fn room_speaker(m: &Memory, room: u32, save: u32, row: u32) -> Option<bool> {
    let slot = m.plain_read32(room.checked_add(0x64 + row * 16)?)? as i16;
    let count = m.plain_read32(room.checked_add(0xf4)?)?;
    if slot < 0 || slot as u32 >= count.min(8) {
        return None;
    }
    let speaker = m.plain_read32(room.checked_add(0x28 + slot as u32 * 4)?)?;
    if speaker == 0 {
        return None;
    }
    // The room id and the per-actor mask come from the active speaker
    // record. Duplicate names and reordered actors are both common.
    let id = m.plain_read32(speaker)? & 0xffff;
    let mask = m.plain_read32(speaker.checked_add(0x50)?)? >> 16 & 255;
    let flags = m.plain_read32(save.checked_add(0x27f40 + (id & !3))?)?;
    if (flags >> (8 * (id & 3))) & mask != 0 {
        return Some(true);
    }
    let pending = words::<12>(m, room.checked_add(0x108 + slot as u32 * 12)?)?;
    Some((word(&pending, 0) as i32) < word(&pending, 4) as i32 || (word(&pending, 8) as i32) < 5)
}

fn speech(m: &Memory, window: u32, count: usize) -> Option<Speech> {
    if count > 8 {
        return None;
    }
    let mode = words::<8>(m, window.checked_add(0x1a10)?)?;
    let mut rows = 0;
    let dots = if mode[0] != 0 {
        // Scripted conversations provide four row switches and their own
        // opacity values instead of a room roster.
        for i in 0..count.min(4) {
            rows |= u8::from(mode[1 + i] != 0) << i;
        }
        let alpha = words::<12>(m, window.checked_add(0x1a1c)?)?;
        std::array::from_fn(|i| (f32::from_bits(word(&alpha, i * 4)) * 255.) as u8)
    } else {
        let room = m.plain_read32(0x588124)?;
        if room == 0 {
            return None;
        }
        let save = m.plain_read32(0x57f69c)?;
        let mut roster = false;
        for i in 0..count {
            if let Some(unread) = room_speaker(m, room, save, i as u32) {
                roster = true;
                rows |= u8::from(unread) << i;
            }
        }
        if !roster {
            return None;
        }
        speech_dots(m.plain_read32(room.checked_add(0x168)?)?)
    };
    // Keep the roster layout after the last conversation, without animating invisible dots.
    Some(Speech {
        rows,
        dots: if rows != 0 { dots } else { [0; 3] },
    })
}

#[test]
fn room_dots_follow_the_speakers_clock() {
    assert_eq!(speech_dots(0), [0; 3]);
    assert_eq!(speech_dots(180), [255, 255, 0]);
    assert_eq!(speech_dots(29 + 15), [51, 204, 255]);
    assert_eq!(speech_dots(838), [0; 3]);
}

/// Decode the game's logical text rows. This reads character codes and control sequences only.
/// No dependence on raster positions, glyph images, or presentation order.
pub fn choices(m: &Memory) -> Option<Choice> {
    let window = m.plain_read32(0x57f590)?;
    let win = words::<0x40>(m, window)?;
    let count = word(&win, 0x20) as usize;
    let row = word(&win, 0x18) as usize;
    if !matches!(win[8], 1 | 2) || win[9] != 11 || !(1..=12).contains(&count) || row >= count {
        return None;
    }
    let lines = logical_lines(m, word(&win, 4), count)?;
    if lines.iter().any(String::is_empty) {
        return None;
    }
    Some(Choice {
        row: row as u8,
        interactive: win[8] == 1,
        speech: speech(m, window, count),
        lines,
    })
}

// The camp and battle grids read the same save slots (0x26fa90).
// The last four bytes are the three deployed indices and the stock limit.
pub fn stock(m: &Memory) -> Option<(u8, u8)> {
    let root = m.plain_read32(0x57f69c)?;
    stock_usage(&words::<28>(m, root.checked_add(0x1d14)?)?)
}

// Fusion uses saved stock order even while the sorted Camp panel is still live.
// The next three bytes are deployed duplicates, followed by capacity.
pub(crate) fn stock_indices(slots: &[u8; 28]) -> impl Iterator<Item = i16> + '_ {
    slots[..24]
        .iter()
        .copied()
        .filter(|&v| v < 24)
        .map(i16::from)
}

fn stock_usage(slots: &[u8; 28]) -> Option<(u8, u8)> {
    let used = stock_indices(slots).count() as u8;
    let limit = slots[27];
    ((1..=24).contains(&limit) && used <= limit).then_some((used, limit))
}

#[test]
fn fusion_stock_keeps_saved_order_across_gaps_and_excludes_party_copies() {
    let mut slots = [0xff; 28];
    slots[..9].copy_from_slice(&[2, 6, 0xff, 7, 0, 3, 4, 24, 1]);
    slots[24..].copy_from_slice(&[1, 3, 4, 8]);
    assert_eq!(
        stock_indices(&slots).collect::<Vec<_>>(),
        [2, 6, 7, 0, 3, 4, 1]
    );
}

#[test]
fn stock_ignores_deployed_duplicates_and_empty_cells() {
    let mut slots = [0xff; 28];
    slots[..7].copy_from_slice(&[2, 6, 7, 0, 3, 4, 1]);
    slots[24..].copy_from_slice(&[1, 3, 4, 8]);
    assert_eq!(stock_usage(&slots), Some((7, 8)));
    slots[7] = 23;
    assert_eq!(stock_usage(&slots), Some((8, 8)));
    slots[27] = 7;
    assert_eq!(stock_usage(&slots), None);
    slots[27] = 24;
    slots[0] = 0xff;
    assert_eq!(stock_usage(&slots), Some((7, 24)));
}

pub fn roster(m: &Memory) -> Vec<Option<crate::battle::Unit>> {
    let Some(root) = m.plain_read32(0x57f69c).filter(|&v| v <= 0x40000000) else {
        return vec![];
    };
    let Some(slots) = words::<28>(m, root + 0x1d14) else {
        return vec![];
    };
    let stock = stock_indices(&slots).collect::<Vec<_>>();
    let panel = m
        .plain_read32(0x57f268)
        .and_then(|p| p.checked_add(0xa80))
        .and_then(|p| words::<192>(m, p));
    let order = panel
        .map(|data| {
            (0..stock.len())
                .map(|i| half(&data, i * 8) as i16)
                .collect::<Vec<_>>()
        })
        .filter(|v| {
            let mut original = stock.clone();
            original.sort_unstable();
            let mut order = v.clone();
            order.sort_unstable();
            original == order
        })
        .unwrap_or(stock);
    std::iter::once(-1)
        .chain(
            slots[24..27]
                .iter()
                .map(|&v| if v < 24 { v as i16 } else { -4 }),
        )
        .chain(order)
        .map(|idx| crate::battle::unit(m, root, idx))
        .collect()
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Settings {
    pub current: Option<u8>,
    pub labels: Vec<String>,
    pub help: String,
    pub levels: Option<[u8; 3]>,
    pub row: u8,
    pub ready: bool,
}
pub fn settings(m: &Memory) -> Option<Settings> {
    if let Some((base, p)) = m
        .plain_read32(0x57f230)
        .and_then(|p| Some((p, words::<0xc4>(m, p)?)))
    {
        let state = word(&p, 0x64);
        let count = half(&p, 0x78) as usize;
        let row = word(&p, 0x88) as usize;
        if (1..=3).contains(&state) && (1..=5).contains(&count) && row < count {
            let h = table(m, 0x36, 1)?;
            let id = word(&p, 0x98 + 8 * row);
            let help = if id < h.count && h.stride == 68 {
                text(&m.text_codec, &words::<68>(m, h.base + h.stride * id)?)
            } else {
                String::new()
            };
            let labels = (0..count)
                .map(|i| crate::data::difficulty(m, word(&p, 0x94 + 8 * i) as u8))
                .collect::<Option<Vec<_>>>()?;
            // 0x202ba4 distinguishes the saved difficulty ID from
            // the highlighted row. The order also depends on the DLC.
            let current = (p[0xc0] != 0)
                .then(|| m.plain_read32(base.checked_add(0x4c4)?))
                .flatten()
                .and_then(|id| (0..count).find(|i| word(&p, 0x94 + 8 * i) == id))
                .map(|i| i as u8);
            return Some(Settings {
                current,
                labels,
                help,
                levels: None,
                row: row as u8,
                ready: state == 2,
            });
        }
    }
    let p = words::<0x160>(m, m.plain_read32(0x589164)?)?;
    let row = word(&p, 0x110);
    if p[4] != 0 || word(&p, 8) != 1 || word(&p, 0x100) != 3 || row >= 3 {
        return None;
    }
    let levels = std::array::from_fn(|i| word(&p, 0x28 + i * 4).min(10) as u8);
    Some(Settings {
        current: None,
        labels: vec![
            crate::i18n::BGM_VOLUME.into(),
            crate::i18n::SE_VOLUME.into(),
            crate::i18n::VOICE_VOLUME.into(),
        ],
        levels: Some(levels),
        row: row as u8,
        ready: true,
        help: crate::i18n::LEFT_RIGHT_ADJUST_X_RESET.into(),
    })
}

pub fn choice_help(m: &Memory) -> Vec<String> {
    // A confirmation (e.g. accepting a free heal) can retain the
    // previous menu's help buffer while disabling the description.
    let state = m
        .plain_read32(0x57f0c8)
        .and_then(|p| p.checked_add(0x5e8))
        .and_then(|p| m.plain_read32(p));
    // The restart selector uses the inline pair of description lines
    // with owner 0xa9. It clears the visibility bit on confirmation.
    if matches!(state, Some(0x10000 | 0x100a9)) {
        help(m)
    } else {
        Vec::new()
    }
}
pub fn help(m: &Memory) -> Vec<String> {
    let Some(work) = m
        .plain_read32(0x57f0c8)
        .and_then(|p| p.checked_add(0x5e8))
        .and_then(|p| words::<156>(m, p))
    else {
        return vec![];
    };
    if work[2] != 1 {
        return vec![];
    }
    if work[0x94] == 1 {
        return logical_lines(m, word(&work, 0x90), 2)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
    }
    [
        text(&m.text_codec, &work[8..72]),
        text(&m.text_codec, &work[72..136]),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect()
}
// Both grids have their own cursor. After switching zoom, only the
// committed slot is reliable. Cancel retains its index but changes phase.
pub fn source_slot(m: &Memory, mode: u8) -> Option<usize> {
    let p = m.plain_read32(0x57f268)?;
    let a = words::<0x44>(m, p)?;
    match (mode, word(&a, 0x1c), word(&a, 0x24)) {
        (4 | 26, 4, 8) => {
            let slot = m.plain_read32(p.checked_add(0x9bc)?)?;
            (slot < 24).then(|| slot as usize + 4)
        }
        (4 | 26, 6, 8) => {
            let slot = m.plain_read32(p.checked_add(0x9b8)?)?;
            (1..4).contains(&slot).then_some(slot as usize)
        }
        // Healing stores a save-record index. Find it in the sorted roster.
        // The grid is already targeting on first entry (0). State 21
        // is the return from a cast with another target available.
        // Group casts keep the same source across repeat uses (22).
        (2, 8, 0 | 21) | (2, 21, 8) | (2, 10, 0 | 22) | (2, 22, 10) => {
            let caster = half(&a, 0x38);
            if caster == u16::MAX {
                return Some(0);
            }
            let stock = words::<192>(m, p.checked_add(0xa80)?)?;
            (caster < 24).then_some(())?;
            stock
                .chunks_exact(8)
                .position(|s| half(s, 0) == caster)
                .map(|i| i + 4)
        }
        _ => None,
    }
}

// Group actions have no directional cursor. The game marks the whole
// party and the occupied stock positions, except duplicates of fielded
// demons. Preserve the live sort order for targeting and hit testing.
pub fn group_slots(roster: &[Option<crate::battle::Unit>]) -> u32 {
    let mut mask = 0;
    for (i, slot) in roster.iter().take(28).enumerate() {
        let Some(unit) = slot else { continue };
        if i < 4 || !roster.iter().take(4).flatten().any(|u| u.id == unit.id) {
            mask |= 1 << i;
        }
    }
    mask
}

pub struct FieldPanel {
    pub row: u8,
    pub count: u8,
    pub group: bool,
    pub zoom: bool,
    pub ready: bool,
}

pub fn field_panel(m: &Memory) -> Option<FieldPanel> {
    let p = m.plain_read32(0x57f268)?;
    let a = words::<0x44>(m, p)?;
    // During recovery the previous grid stays visible, without input.
    let (group, ready) = match (word(&a, 0x1c), word(&a, 0x20)) {
        (8, _) => (false, true),
        (10, _) => (true, true),
        (21, 8) => (false, false),
        (22, 10) => (true, false),
        _ => return None,
    };
    let zoom = a[0x42] != 0;
    let (row, count) = grid_cursor(m, p, 8, zoom)?;
    Some(FieldPanel {
        row: if group { 0 } else { row },
        count,
        group,
        zoom,
        ready,
    })
}

pub fn panel_cursor(m: &Memory) -> Option<(u8, u8, bool)> {
    let p = m.plain_read32(0x57f268)?;
    let a = words::<0x44>(m, p)?;
    let zoom = a[0x42] != 0;
    let (row, count) = grid_cursor(m, p, word(&a, 0x1c), zoom)?;
    Some((row, count, zoom))
}

fn grid_cursor(m: &Memory, p: u32, mode: u32, alt: bool) -> Option<(u8, u8)> {
    let (at, base) = match mode {
        4 => (0xc24, 0),
        6 => (if alt { 0xcec } else { 0xc88 }, 4),
        8 => (if alt { 0xdb4 } else { 0xd50 }, 0),
        _ => return None,
    };
    let g = words::<0x64>(m, p.checked_add(at)?)?;
    let idx = word(&g, 0x54)
        .checked_mul(word(&g, 0x38))?
        .checked_add(word(&g, 0x58))?;
    let len = word(&g, 0x50);
    if len > 28 || idx >= len {
        return None;
    }
    Some(((idx + base) as u8, (len + base) as u8))
}

pub(crate) fn logical_lines(m: &Memory, ptr: u32, count: usize) -> Option<Vec<String>> {
    let b = words::<0x18>(m, ptr)?;
    let chars = word(&b, 0);
    let n = word(&b, 8);
    if !(1..=2048).contains(&n) {
        return None;
    }
    let mut lines = vec![Vec::<u8>::new(); count];
    let mut row_index = 0;
    for i in 0..n {
        let record = words::<12>(m, chars.checked_add(i * 0x20)?)?;
        let code = half(&record, 0);
        if code == 0xf802 || code == 0xffff {
            break;
        }
        if code == 0xf801 {
            row_index += 1;
            if row_index == count {
                break;
            }
        }
        if matches!(code, 0 | 0xf800..=0xffff) {
            continue;
        }
        let line = &mut lines[row_index];
        if code >= 0x8100 && code < 0xfd00 {
            line.extend(code.to_be_bytes())
        } else if (0x20..=0x7e).contains(&code) {
            line.push(code as u8)
        }
    }
    let lines = lines
        .into_iter()
        .map(|b| text(&m.text_codec, &b))
        .collect::<Vec<_>>();
    Some(lines)
}
