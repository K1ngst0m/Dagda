pub mod combat;
mod search;
use crate::{
    battle::{demon_model, demon_name},
    game::{word, words},
    inventory::List,
};
pub use search::{OPTIONS, SEARCH};
use zakuro_core::memory::Memory;
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct Pair {
    pub portraits: [u16; 3],
    pub new: bool,
    pub result: String,
    pub level: u16,
    pub parents: String,
}
fn species(m: &Memory, p: u32) -> Option<[u16; 3]> {
    let raw = words::<8>(m, p)?;
    let [a, b] = [word(&raw, 0), word(&raw, 4)];
    Some([
        (a & 32767) as u16,
        ((a >> 15) & 32767) as u16,
        ((b >> 2) & 32767) as u16,
    ])
}
fn pair(m: &Memory, p: u32) -> Option<Pair> {
    let [left, right, result] = species(m, p)?;
    if result == 0 {
        return None;
    }
    let portraits = [left, right, result].map(|id| {
        demon_model(m, id)
            .and_then(|v| v.checked_add(1))
            .unwrap_or(0)
    });
    Some(Pair {
        portraits,
        new: registered(m, result) == Some(false),
        level: (m.plain_read32(crate::battle::demon_record(m, result)? + 4)? >> 16) as u16,
        result: demon_name(m, result)?,
        parents: format!("{}  +  {}", demon_name(m, left)?, demon_name(m, right)?),
    })
}
pub fn recommendations(m: &Memory) -> Vec<Pair> {
    let Some(p) = m
        .plain_read32(0x57f290)
        .filter(|v| (0x100000..0x40000000).contains(v))
    else {
        return vec![];
    };
    (0..3).filter_map(|i| pair(m, p + 0x9078 + i * 8)).collect()
}
use crate::{
    battle::skill_name,
    data::half,
    inventory::{skill_icon, Entry},
};
fn skills(
    m: &Memory,
    species: u16,
    slots: &[u8],
    n: usize,
    row: u32,
    start: u32,
    editing: bool,
) -> Option<List> {
    if row >= 10 || n > 96 || start as usize > n {
        return None;
    }
    let mut entries = vec![];
    let mut skills = vec![];
    for i in start as usize..(n + usize::from(editing)).min(start as usize + 10) {
        if i == n {
            entries.push(Entry {
                name: crate::i18n::END.into(),
                ..Default::default()
            });
            continue;
        }
        let id = half(slots, i * 2);
        skills.push(crate::inventory::preview_skill(m, species, id).unwrap_or_default());
        entries.push(Entry {
            marker: Default::default(),
            id,
            name: if id == 0 {
                "—".into()
            } else {
                skill_name(m, id)
            },
            icon: skill_icon(m, id),
            detail: String::new(),
        });
    }
    Some(List {
        mode: if editing { PARENTS } else { PREVIEW },
        heading: if editing {
            crate::i18n::PARENT_SKILLS
        } else {
            crate::i18n::FUSION_SKILLS
        }
        .into(),
        row: row as u8,
        start: start as u16,
        total: (n + usize::from(editing)) as u16,
        ready: row < entries.len() as u32,
        entries,
        skills,
        help: crate::menu::help(m),
        ..Default::default()
    })
}

fn inheritance_grids(s: &[u8; 0x350]) -> Option<(usize, u32, bool)> {
    // The left cursor owns the unlocked slots. +0x324 is the number of
    // parent skills and can exceed both the slot count and the row limit.
    let count = word(s, 0x2a0) as usize;
    let row = word(s, 0x2a4);
    if !(1..=8).contains(&count) || row as usize >= count || s[0x32a] > 1 {
        return None;
    }
    Some((count, row, s[0x32a] != 0))
}

#[test]
fn selecting_a_slot_and_choosing_its_skill_are_distinct_actions() {
    let mut s = [0; 0x350];
    s[0x2a0] = 4;
    s[0x2a4] = 3;
    s[0x324] = 12;
    assert_eq!(inheritance_grids(&s), Some((4, 3, false)));
    s[0x32a] = 1;
    assert_eq!(inheritance_grids(&s), Some((4, 3, true)));
    s[0x2a4] = 4;
    assert!(inheritance_grids(&s).is_none());
}
pub const INHERIT: u8 = 161;
pub const PARENTS: u8 = 103;
fn inheritance(m: &Memory, ptr: u32) -> Option<List> {
    let s = words::<0x350>(m, ptr + 0x8b60)?;
    let (count, row, choosing) = inheritance_grids(&s)?;
    let status = m.plain_read32(0x588fe8)?;
    let species = m.plain_read32(status.checked_add(0x598)?)? as u16;
    let mut slots = skills(m, species, &s[..16], count, row, 0, false)?;
    slots.mode = INHERIT;
    slots.heading = crate::i18n::INHERITING.into();
    let parents = skills(
        m,
        species,
        &s[16..],
        word(&s, 0x320) as usize,
        word(&s, 0x2d4),
        word(&s, 0x2d8),
        true,
    )?;
    // Both cursors persist. Only the focused grid should accept a click.
    let (mut active, other) = if choosing {
        (parents, slots)
    } else {
        (slots, parents)
    };
    active.other_skills = Some(Box::new(other));
    active.result_portrait = crate::battle::portrait_key(m, species);
    active.learnable = crate::inventory::learnable(m, status)?;
    Some(active)
}

pub fn search_page(mode: u8) -> bool {
    matches!(mode, SEARCH | OPTIONS)
}

pub const COMPACT: u8 = 160;
pub const RECIPE: u8 = 159;
pub const PREVIEW: u8 = 102;
pub const RECOMMENDED: u8 = 164;
pub fn recommended(m: &Memory, camp: &crate::menu::Camp) -> Option<List> {
    if camp.selected_unit as usize >= camp.pairs.len() {
        return None;
    }
    match camp.state {
        6 => {
            let mut list = crate::database::grid(
                RECOMMENDED,
                crate::i18n::RECOMMENDED,
                camp.pairs.len() as u32,
                0,
                camp.selected_unit.into(),
            );
            for pair in &camp.pairs {
                list.entries.push(Entry {
                    name: pair.result.clone(),
                    detail: pair.parents.clone(),
                    ..Entry::default()
                });
            }
            list.help = crate::menu::help(m);
            Some(list)
        }
        8 => inspect(m, None),
        _ => None,
    }
}

// USA v2, 0x2c277c. App bonuses replace one another. The value at
// Unite+0x90a4 is derived from registered demons, not the player's cap.
fn level_limit(level: u16, extended: bool, app: impl Fn(u16) -> bool) -> u16 {
    if app(0x29) {
        return 999;
    }
    let bonus = [
        (3, 15),
        (2, 12),
        (1, 9),
        (0x28, 6),
        (0x27, 4),
        (0x26, 2),
        (0x25, 1),
    ]
    .into_iter()
    .find_map(|(id, n)| app(id).then_some(n))
    .unwrap_or(0);
    level
        .saturating_add(bonus)
        .min(if extended { 999 } else { 99 })
}
pub(super) fn limit(m: &Memory) -> Option<u16> {
    let save = m.plain_read32(0x57f69c)?;
    let apps = save.checked_add(0x2d68)?;
    let extended = crate::menu::bit(m, save.checked_add(0x5558)?, 0x534);
    let level = (m.plain_read32(save.checked_add(0xf0)?)? >> 16) as u16;
    Some(level_limit(level, extended, |id| {
        crate::menu::bit(m, apps, id)
    }))
}
#[test]
fn cathedral_limit_follows_installed_apps_and_story_cap() {
    assert_eq!(level_limit(28, false, |_| false), 28);
    assert_eq!(level_limit(28, false, |i| (0x25..=0x27).contains(&i)), 32);
    assert_eq!(level_limit(97, false, |i| i == 3), 99);
    assert_eq!(level_limit(97, true, |i| i == 3), 112);
    assert_eq!(level_limit(28, false, |i| i == 0x29), 999);
}

pub const BIO: u8 = 158;
// The status screen can use the "seen" bit. Special fusion instead
// requires the material to be in stock or registered in the compendium.
fn registered(m: &Memory, id: u16) -> Option<bool> {
    if !(1..=0x500).contains(&id) {
        return None;
    }
    let save = m.plain_read32(0x57f69c)?;
    Some(m.plain_read32(save.checked_add(0x5f40 + 80 * u32::from(id))?)? & 0x20000 != 0)
}

fn recipe(m: &Memory, result: u16) -> Option<Vec<u16>> {
    let t = crate::data::table(m, 5, 4)?;
    if t.stride != 28 || t.count > 512 {
        return None;
    }
    for i in 0..t.count {
        let p = t.base + i * t.stride;
        if (m.plain_read32(p + 24)? >> 16) as u16 == result {
            let data = words::<28>(m, p)?;
            return Some(
                (1..13)
                    .map(|n| half(&data, n * 2))
                    .take_while(|&id| id != 0)
                    .collect(),
            );
        }
    }
    None
}

fn missing_material(
    m: &Memory,
    result: u16,
    stock: &[Option<crate::battle::Unit>],
    recipes: &crate::dlc::Recipes,
) -> Option<bool> {
    Some(
        recipes
            .get(&result)
            .cloned()
            .or_else(|| recipe(m, result))?
            .iter()
            .any(|id| {
                !stock.iter().flatten().any(|u| u.id == *id) && registered(m, *id) != Some(true)
            }),
    )
}
fn card(m: &Memory, id: u16, level: Option<u16>, hidden: bool) -> Option<Entry> {
    let p = crate::battle::demon_record(m, id)?;
    let race = search::race(m, (m.plain_read32(p)? >> 16) as u16)?;
    let level = level.unwrap_or((m.plain_read32(p + 4)? >> 16) as u16);
    Some(Entry {
        marker: Default::default(),
        id: if hidden {
            0
        } else {
            demon_model(m, id)?.checked_add(1)?
        },
        name: if hidden {
            "???".into()
        } else {
            demon_name(m, id)?
        },
        detail: format!("Lv. {level}   {race}"),
        icon: None,
    })
}
fn material(m: &Memory, stock: &[Option<crate::battle::Unit>], id: u16) -> Option<Entry> {
    let level = stock.iter().flatten().find(|u| u.id == id).map(|u| u.level);
    let missing = level.is_none() && !registered(m, id)?;
    let mut e = card(m, id, level, missing)?;
    if !missing && level.is_none() {
        e.detail.push_str("   /   Book");
    }
    Some(e)
}

fn components(m: &Memory, ptr: u32) -> Option<List> {
    let data = words::<28>(m, ptr + 0x5238)?;
    let result = half(&data, 0);
    let stock = crate::menu::roster(m);
    let entries = (1..13)
        .map(|i| half(&data, i * 2))
        .take_while(|&id| id != 0)
        .map(|id| material(m, &stock, id))
        .collect::<Option<Vec<_>>>()?;
    if entries.is_empty() {
        return None;
    }
    let hidden = entries.iter().any(|e| e.id == 0) && !registered(m, result)?;
    let title = card(m, result, None, hidden)?;
    Some(List {
        mode: RECIPE,
        heading: format!("{}   {}", title.detail, title.name),
        total: entries.len() as u16,
        entries,
        help: crate::menu::help(m),
        ready: true,
        ..Default::default()
    })
}
// When opened from the pair / component screen the status controller
// uses tab 4 or 5 for the result. Its visible sheet is at +0x518.
// Hidden recipes still have real skill and biography records in memory.
fn inspect(m: &Memory, special: Option<&crate::dlc::Recipes>) -> Option<List> {
    let status = m
        .plain_read32(0x588fe8)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let key = m.plain_read32(status.checked_add(0x598)?)?;
    let id = key as u16;
    let masked = match special {
        Some(recipes) => {
            !registered(m, id)? && missing_material(m, id, &crate::menu::roster(m), recipes)?
        }
        None => false,
    };
    match m.plain_read32(status + 0x518)? {
        0x18 if masked => Some(crate::database::profile(m, id, crate::i18n::PROFILE, 0, 0)),
        0x18 => crate::database::status_tab(m, status, 5),
        3 => {
            let mut l = crate::database::status_tab(m, status, 3)?;
            if masked {
                for e in &mut l.entries {
                    e.id = 0;
                    e.name = "???".into();
                }
                l.skills.clear();
                l.help = vec!["???".into()];
            }
            l.learnable = crate::inventory::learnable(m, status)?;
            Some(l)
        }
        _ => None,
    }
}
pub const CEREMONY: u8 = 110;
pub const SKIP_BUTTON: (i32, i32, i32) = (1095, 25, 152);

// The combination picker indexes the full recipe table through an
// ordered array of halfwords. Recommended fusions bypass the picker.
fn combination_index(m: &Memory, ptr: u32, row: u32) -> Option<u32> {
    if row >= 1501 {
        return None;
    }
    let a = ptr + 0x6832 + row * 2;
    let idx = half(&words::<4>(m, a & !3)?, (a & 2) as usize) as u32;
    (idx < 1501).then_some(idx)
}

fn combination_row(total: u32, row: u32, start: u32) -> Option<u32> {
    let i = start.checked_add(row)?;
    (total <= 1501 && i < total).then_some(i)
}

#[test]
fn combination_selection_includes_scroll_and_allows_direct_fusion() {
    assert_eq!(combination_row(1, 0, 0), Some(0));
    assert_eq!(combination_row(12, 9, 2), Some(11));
    assert_eq!(combination_row(0, 0, 0), None);
    assert_eq!(combination_row(10, 9, 1), None);
    assert_eq!(combination_row(10, 1, u32::MAX), None);
}

// When an accident rewrites the recipe, the unit prepared before the
// ceremony still contains the original species. The lower screen reports
// the error and leaves the reveal of the new demon to the upper screen.
fn fusion_accident(preview: u16, result: u16) -> bool {
    (1..=0x500).contains(&preview) && preview != result
}

#[test]
fn fusion_accidents_require_a_valid_different_preview() {
    assert!(fusion_accident(204, 382));
    assert!(!fusion_accident(204, 204));
    assert!(!fusion_accident(0, 382));
    assert!(!fusion_accident(u16::MAX, 382));
}

fn ceremony(m: &Memory, ptr: u32) -> Option<List> {
    let result = m.plain_read32(ptr + 0x67c8)? as u16;
    if !(1..=0x500).contains(&result) {
        return None;
    }
    let preview = (m.plain_read32(ptr + 0x66fc)? >> 16) as u16;
    let heading = if fusion_accident(preview, result) {
        crate::i18n::FUSION_ERROR.into()
    } else {
        demon_name(m, result)?
    };
    let grid = words::<12>(m, ptr + 0x67e8)?;
    let selected = combination_row(word(&grid, 0), word(&grid, 4), word(&grid, 8))
        .and_then(|row| combination_index(m, ptr, row));
    let parents = if let Some(data) = words::<28>(m, ptr + 0x5238).filter(|v| half(v, 0) == result)
    {
        (1..13)
            .map(|i| half(&data, 2 * i))
            .take_while(|&id| id != 0)
            .collect()
    } else {
        // A previous search may still be in memory. Never identify the
        // parents from an unrelated recipe, even during a transition.
        selected
            .into_iter()
            .chain([0])
            .filter_map(|idx| species(m, ptr + 0x13b8 + 8 * idx))
            .find(|ids| ids[2] == result)
            .map(|[a, b, _]| vec![a, b])
            .unwrap_or_default()
    };
    let entries = parents
        .into_iter()
        .filter_map(|id| card(m, id, None, false))
        .collect();
    Some(List {
        mode: CEREMONY,
        heading,
        entries,
        ready: crate::dialogue::read(m) == Some(crate::dialogue::SKIP),
        ..Default::default()
    })
}

// During opening the result cursor has already published ten rows,
// but the task stays in phase 6 until the animation finishes. Phase 6
// alone cannot distinguish the list from a genuine portrait grid.
fn compact_results(phase: u32, grid: [u32; 3]) -> bool {
    phase == 7 || (phase == 6 && grid == [10, 1, 10])
}
#[test]
fn results_keep_their_layout_while_opening() {
    for phase in [6, 7] {
        assert!(compact_results(phase, [10, 1, 10]));
    }
    assert!(!compact_results(6, [3, 1, 3]));
}
pub const QUESTIONS: u8 = 167;
fn questions(m: &Memory, ptr: u32) -> Option<List> {
    let t = crate::data::table(m, 0x24, 1).filter(|t| t.stride == 64)?;
    let grid = words::<20>(m, ptr + 0x9160)?;
    let cap = word(&grid, 0);
    let total = word(&grid, 4);
    let row = word(&grid, 8);
    let start = word(&grid, 12);
    if cap != 10 || total > t.count || row >= cap || start >= total || row >= total - start {
        return None;
    }
    let mut list = crate::database::grid(QUESTIONS, crate::i18n::MIDO, total, start, row);
    for i in start..total.min(start + cap) {
        let r = words::<64>(m, t.base + i * t.stride)?;
        list.entries.push(crate::inventory::Entry {
            id: i as u16,
            name: crate::data::text(&m.text_codec, &r[8..]),
            detail: String::new(),
            marker: Default::default(),
            icon: None,
        });
    }
    Some(list)
}
// The roster starts changing the name rail before the fusion controller
// enters phase 36. Destination 25 closes the picker, 16 switches tabs.
pub fn leaving_picker(m: &Memory) -> bool {
    let Some(ptr) = m
        .plain_read32(0x57f268)
        .filter(|v| (0x100000..0x40000000).contains(v))
    else {
        return false;
    };
    m.plain_read32(ptr + 0x20) == Some(25) && m.plain_read32(ptr + 0x34) == Some(1)
}
pub fn list(m: &Memory, recipes: &crate::dlc::Recipes) -> Option<List> {
    let ptr = m
        .plain_read32(0x57f290)
        .filter(|v| (0x100000..0x40000000).contains(v))?;
    let state = m.plain_read32(ptr + 0x400)?;
    match state {
        3 => questions(m, ptr),
        35 => inspect(m, (m.plain_read32(ptr + 0x404)? == 27).then_some(recipes)),
        28 => components(m, ptr),
        11 | 27 => {
            let special = state == 27;
            let cursor = words::<12>(m, ptr + if special { 0x8ecc } else { 0x61f4 })?;
            let n = word(&cursor, 0) as usize;
            let pos = word(&cursor, 4).checked_add(word(&cursor, 8))? as usize;
            if n > 508 || pos >= n {
                return None;
            }
            let view = words::<28>(m, ptr + if special { 0x8eb0 } else { 0x61d8 })?;
            let compact = compact_results(word(&view, 0), [16, 20, 24].map(|off| word(&view, off)));
            let cols = if compact { 10 } else { 4 };
            let start = if compact {
                word(&cursor, 8) as usize
            } else {
                (pos / cols) * cols
            };
            if pos - start >= cols {
                return None;
            }
            let ids = words::<1016>(m, ptr + 0x62a0)?;
            let stock = if special {
                crate::menu::roster(m)
            } else {
                vec![]
            };
            let mut entries = vec![];
            let mut labels = vec![];
            for i in start..n.min(start + cols) {
                let id = half(&ids, i * 2);
                let new = !registered(m, id)?;
                let hidden = special && new && missing_material(m, id, &stock, recipes)?;
                entries.push(card(m, id, None, hidden)?);
                labels.push(if new {
                    crate::i18n::NEW.into()
                } else {
                    String::new()
                });
            }
            let name = if special {
                crate::i18n::SPECIAL_FUSION
            } else {
                crate::i18n::FUSION_RESULTS
            };
            Some(List {
                mode: if compact { COMPACT } else { 108 },
                heading: format!(
                    "{name}     {}    Lv. {}",
                    crate::i18n::FUSION_LIMIT,
                    limit(m)?
                ),
                row: (pos - start) as u8,
                start: start as u16,
                total: n as u16,
                entries,
                secondary: labels,
                help: crate::menu::help(m),
                ready: true,
                ..Default::default()
            })
        }
        13 => {
            let grid = words::<12>(m, ptr + 0x67e8)?;
            let total = word(&grid, 0);
            let row = word(&grid, 4);
            let start = word(&grid, 8);
            if combination_row(total, row, start).is_none() {
                return None;
            }
            let mut entries = vec![];
            let mut heading = String::new();
            for i in start..total.min(start + 10) {
                let idx = combination_index(m, ptr, i)?;
                let p = pair(m, ptr + 0x13b8 + 8 * idx)?;
                heading = p.result;
                entries.push(Entry {
                    name: p.parents,
                    ..Default::default()
                });
            }
            Some(List {
                mode: 109,
                heading: format!("{}   /   {heading}", crate::i18n::COMBINE),
                row: row as u8,
                start: start as u16,
                total: total as u16,
                entries,
                help: crate::menu::help(m),
                ready: true,
                ..Default::default()
            })
        }
        24 => ceremony(m, ptr),
        19 => {
            let s = words::<16>(m, ptr + 0x8b60)?;
            let status = m.plain_read32(0x588fe8)?;
            if m.plain_read32(status.checked_add(0x518)?)? == 0x18 {
                let mut profile = crate::database::status_tab(m, status, 5)?;
                profile.mode = BIO;
                return Some(profile);
            }
            let cursor = words::<12>(m, status.checked_add(0x608)?)?;
            let mut preview = skills(
                m,
                m.plain_read32(status.checked_add(0x598)?)? as u16,
                &s,
                (word(&cursor, 0) as usize).min(8),
                word(&cursor, 4),
                0,
                false,
            )?;
            preview.learnable = crate::inventory::learnable(m, status)?;
            Some(preview)
        }
        // Phase 16 is the transfer animation between these same two
        // columns. Both lists stay visible, but neither accepts input.
        15 | 16 => {
            let mut list = inheritance(m, ptr)?;
            list.ready &= state == 15;
            Some(list)
        }
        5 | 6 | 9 => search::read(m, ptr, state),
        _ => None,
    }
}

mod book;
pub use book::{book, BOOK, PREVIOUS, REGISTER};

// Basic fusion uses the shared party cursor. The party controller builds
// a per-slot table of prospective offspring after the first selection.
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct Selection {
    pub first: Option<u16>,
    pub result: Option<(String, u16)>,
    pub message: bool,
    pub compact: bool,
}
pub const FIRST: u8 = 130;
pub const SECOND: u8 = 131;
pub const COMPACT_FIRST: u8 = 132;
pub const COMPACT_SECOND: u8 = 133;
pub fn grid(mode: u8, count: u8) -> (i32, i32, i32, i32, u8) {
    if matches!(mode, COMPACT_FIRST | COMPACT_SECOND) {
        (
            36,
            353,
            168,
            (252 / i32::from(count.clamp(1, 28).div_ceil(4))).min(52),
            28,
        )
    } else {
        (36, 353, 168, 68, 12)
    }
}
use zakuro_core::services::hid::PadState as Pad;
pub const SHORTCUTS: [(Pad, &str); 4] = [
    (Pad::L, crate::i18n::PROFILE),
    (Pad::R, crate::i18n::SKILL_LABEL),
    (Pad::Y, crate::i18n::ZOOM),
    (Pad::X, crate::i18n::SORT),
];
impl Selection {
    pub fn mode(&self) -> u8 {
        match (self.compact, self.first.is_some()) {
            (false, false) => FIRST,
            (false, true) => SECOND,
            (true, false) => COMPACT_FIRST,
            (true, true) => COMPACT_SECOND,
        }
    }
}

pub fn selection(m: &Memory) -> Option<Selection> {
    let fusion = m.plain_read32(0x57f290)?;
    let p = m.plain_read32(0x57f268)?;
    if m.plain_read32(fusion.checked_add(0x400)?)? != 30 {
        return None;
    }
    let phase = m.plain_read32(p.checked_add(0x1c)?)?;
    if !matches!(phase, 8 | 13) {
        return None;
    }
    let first = u16::try_from(m.plain_read32(p.checked_add(0xe7c)?)?).ok();
    let result = first.and_then(|_| {
        let (row, ..) = crate::menu::panel_cursor(m)?;
        let pos = u32::from(row) * 2;
        let data = m.plain_read32(p.checked_add(0x103c + (pos & !3))?)?;
        let id = (data >> (8 * (pos & 2))) as u16;
        if id == 0 || id == 0xffff {
            return None;
        }
        let level = (m.plain_read32(crate::battle::demon_record(m, id)? + 4)? >> 16) as u16;
        Some((demon_name(m, id)?, level))
    });
    Some(Selection {
        first,
        result,
        message: phase == 13,
        compact: m.plain_read32(p.checked_add(0x40)?)? & 0xff0000 != 0,
    })
}
