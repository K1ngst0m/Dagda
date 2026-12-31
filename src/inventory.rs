//! Live inventory and abilities. A cursor refers to a visible row of a
//! guest-sorted list. Item identifiers are independent of storage indices.
use crate::{
    battle::{skill_name, unit},
    data::{half, table, text},
    game::{word, words},
};
use serde::Serialize;
use zakuro_core::memory::Memory;
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub enum Marker {
    #[default]
    Normal,
    Unavailable,
    Moving,
    Inspected,
    Fresh,
    Thanks,
    Purchased,
    App {
        fresh: bool,
        affordable: bool,
    },
    Checked,
}
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Entry {
    pub marker: Marker,
    pub id: u16,
    pub name: String,
    pub detail: String,
    pub icon: Option<u8>,
}
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct SkillInfo {
    pub rank: i8,
    pub cost: Option<u32>,
    pub caster: Option<Caster>,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Caster {
    pub portrait: u16,
    pub name: String,
    pub ailments: u16,
    pub blocked: bool,
    pub short_mp: bool,
}
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct List {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_portrait: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_skills: Option<Box<List>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillInfo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub learnable: Vec<Option<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<(u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fitting: Option<crate::shop::Fitting>,
    pub confirming: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_partner: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partner_bio: Option<u16>,
    pub heading: String,
    pub mode: u8,
    pub secondary: Vec<String>,
    pub row: u8,
    pub start: u16,
    pub total: u16,
    pub entries: Vec<Entry>,
    pub help: Vec<String>,
    pub ready: bool,
}

fn bank(m: &Memory, id: u16) -> Option<(u32, u32)> {
    let id = id as u32;
    for i in 0..12 {
        let range = words::<12>(m, 0x531158 + 12 * i)?;
        let first = word(&range, 0);
        if (first..=word(&range, 4)).contains(&id) && range[9] == 1 {
            return Some((range[8] as u32, id - first));
        }
    }
    None
}
// uiDrawItemCategoryIcon indexes icon.ttd through requestKindToId.
// Placement order differs from atlas order for both orbs and equipment.
const ICONS: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 14, 15, 16, 17, 18, 19, 30];
fn category_icon(kind: u32, record: &[u8; 76]) -> Option<u8> {
    match kind {
        0 if record[0x23] == 0 => Some(28),
        0 => ICONS.get(record[0x23] as usize).copied(),
        1 | 12 => ICONS.get(record[0x40] as usize).copied(),
        2..=8 => Some([20, 21, 23, 24, 25, 26, 22][kind as usize - 2]),
        9 | 10 => Some(27),
        _ => None,
    }
}

#[test]
fn use_item_icon_kind_for_drops_and_shop_rows() {
    let mut item = [0; 76];
    item[0x40] = 3;
    assert_eq!(category_icon(12, &item), Some(3));
    item[0x40] = 10;
    assert_eq!(category_icon(1, &item), Some(15));
    item[0x40] = 255;
    assert_eq!(category_icon(1, &item), None);
    assert_eq!(category_icon(8, &item), Some(22));
}
pub fn item(m: &Memory, id: u16) -> Option<Entry> {
    read_item(m, id, None).map(|(item, _)| item)
}
pub(crate) fn read_item(
    m: &Memory,
    id: u16,
    targets: Option<&[Option<crate::battle::Unit>]>,
) -> Option<(Entry, u16)> {
    let (kind, offset) = bank(m, id)?;
    let storage = [
        0, 0xf0, 0x168, 0x258, 0x348, 0x438, 0x528, 0x618, 0x708, 0x76c, 0x8fc, 0, 0xf3c,
    ];
    let base = m
        .plain_read32(0x57f69c)?
        .checked_add(0x2dbc + *storage.get(kind as usize)? + offset * 2)?;
    let qty = half(&words::<4>(m, base & !3)?, (base & 2) as usize);
    let p = item_record(m, kind, id)?;
    let name = text(&m.text_codec, &words::<32>(m, p)?);
    let r = words::<76>(m, p)?;
    let icon = category_icon(kind, &r);
    let detail = if (2..=8).contains(&kind) {
        if matches!(kind, 2 | 3 | 8) {
            crate::i18n::power(half(&r, 36), qty)
        } else {
            format!(
                "HP {}  MP {}  ×{}",
                half(&r, 54) as i16,
                half(&r, 56) as i16,
                qty
            )
        }
    } else {
        format!("× {qty}")
    };
    Some((
        Entry {
            marker: if matches!(kind, 1 | 12) && targets.is_some_and(|party| !field_item(&r, party))
            {
                Marker::Unavailable
            } else {
                Marker::Normal
            },
            id,
            name,
            detail,
            icon,
        },
        qty,
    ))
}

pub(crate) fn price(m: &Memory, id: u16, sell: bool) -> Option<u32> {
    let (kind, _) = bank(m, id)?;
    let at = match kind {
        1 | 12 if id == 0x7b2 && !sell => return Some(1_000_000),
        1 | 12 => {
            if sell {
                0x50
            } else {
                0x4c
            }
        }
        2..=8 => {
            if sell {
                0x78
            } else {
                0x74
            }
        }
        10 if sell => 0x2c,
        _ => return None,
    };
    m.plain_read32(item_record(m, kind, id)?.checked_add(at)?)
}
fn item_record(m: &Memory, kind: u32, id: u16) -> Option<u32> {
    let (section, at) = match kind {
        0 => (0, 32),
        1 => (1, 48),
        2..=8 => (2, 32),
        9 => (3, 32),
        10 => (4, 32),
        12 => (6, 48),
        _ => return None,
    };
    // USA 0x19227c and 0x192360 look in the mounted item banks first.
    match section {
        1 | 6 => crate::dlc::record(m, 0x3a8, 108, at, id),
        2 => crate::dlc::record(m, 0x3b4, 128, at, id),
        _ => None,
    }
    .or_else(|| find(m, 8, section, at, id))
}

// The dressing room compares the individual piece, not the hero's
// combined attack (gun + ammunition) or total HP / MP.
pub(crate) fn gear_value(m: &Memory, id: u16, slot: u32) -> Option<i32> {
    let (kind, _) = bank(m, id)?;
    let r = words::<60>(m, item_record(m, kind, id)?)?;
    match slot {
        0..=2 => Some(i32::from(half(&r, 36))),
        3..=5 => Some(i32::from(half(&r, 54) as i16)),
        6 => Some(i32::from(half(&r, 56) as i16)),
        _ => None,
    }
}

pub fn gear_page(mode: u8) -> bool {
    matches!(mode, 5 | 14)
}

pub fn equipment(m: &Memory) -> Option<Vec<Entry>> {
    let slots = words::<16>(m, m.plain_read32(0x57f69c)?.checked_add(0x90)?)?;
    Some(
        (0..7)
            .map(|i| {
                item(m, half(&slots, i * 2)).unwrap_or_else(|| Entry {
                    name: "—".into(),
                    ..Default::default()
                })
            })
            .collect(),
    )
}

pub fn skill_icon(m: &Memory, id: u16) -> Option<u8> {
    // 0x185ed0 selects icon.ttd entry 1049 for passives. Active
    // skills use the low five bits at +0x28, independent of affinity.
    match id {
        0 | 0xffff => None,
        401.. => Some(13),
        _ => ICONS
            .get((m.plain_read32(keyed(m, 4, id)?.checked_add(0x28)?)? & 31) as usize)
            .copied(),
    }
}
pub fn learnable(m: &Memory, status: u32) -> Option<Vec<Option<u8>>> {
    let next = words::<16>(m, status.checked_add(0x5bc)?)?;
    Some(
        (0..8)
            .map(|i| half(&next, i * 2))
            .filter(|id| !matches!(id, 0 | 0xffff))
            .map(|id| skill_icon(m, id))
            .collect(),
    )
}
// Read the same field eligibility as the camp preview (0x2684d0).
// Never invoke the game's restoration or charging code from presentation.
fn field_effect(id: u16, r: &[u8; 0x88], targets: &[Option<crate::battle::Unit>]) -> bool {
    if matches!(id, 140 | 147) {
        return true;
    }
    if r[0x23] != 3 || word(r, 0x28) & 0x200 == 0 {
        return false;
    }
    let effect = r[0x3c] & 0x7f;
    let restore = half(r, 0x3a) & 0xfff != 0 || r[0x4b] != 0;
    eligible_recipient(effect, half(r, 0x86) != 6, restore, false, targets)
}

fn field_item(r: &[u8; 76], targets: &[Option<crate::battle::Unit>]) -> bool {
    // Bit 0 permits field use. Field-only items such as incense can
    // raise a stat even when the optional healing effect would do nothing.
    match r[0x41] & 3 {
        1 => return true,
        3 => (),
        _ => return false,
    }
    let effect = r[0x3a] & 0x7f;
    let hp = half(r, 0x34) != 0 || r[0x38] != 0;
    let mp = half(r, 0x36) != 0 || r[0x39] != 0;
    (effect == 0 && !hp && !mp) || eligible_recipient(effect, true, hp, mp, targets)
}

fn eligible_recipient(
    effect: u8,
    cures: bool,
    hp: bool,
    mp: bool,
    targets: &[Option<crate::battle::Unit>],
) -> bool {
    let cure = match effect {
        _ if !cures => 0,
        22 => 0x3be0,
        23 => 0x80,
        28 => 0x39c0,
        31 => 0x220,
        1..=15 => 1 << effect,
        _ => 0,
    };
    targets.iter().flatten().any(|target| {
        let flags = target.ailments;
        if target.id != 0 && flags & 0x400 != 0 {
            return false;
        }
        if matches!(effect, 1 | 24) {
            return flags & 2 != 0;
        }
        flags & 2 == 0
            && (flags & cure != 0
                || hp && target.hp < target.max_hp
                || mp && target.mp < target.max_mp)
    })
}
#[test]
fn items_distinguish_injury_exhaustion_revival_and_field_only_use() {
    let mut party = [
        None,
        Some(crate::battle::Unit {
            hp: 50,
            max_hp: 50,
            mp: 7,
            max_mp: 20,
            ..Default::default()
        }),
    ];
    let mut r = [0; 76];
    r[0x41] = 3;
    r[0x38] = 100;
    assert!(!field_item(&r, &party));
    r[0x36] = 30;
    assert!(field_item(&r, &party));
    r[0x41] = 2;
    assert!(!field_item(&r, &party));
    r[0x41] = 3;
    r[0x36] = 0;
    let u = party[1].as_mut().unwrap();
    u.hp = 0;
    u.ailments = 2;
    assert!(!field_item(&r, &party));
    r[0x3a] = 1;
    assert!(field_item(&r, &party));
    party[1].as_mut().unwrap().ailments = 0;
    assert!(!field_item(&r, &party));
    r[0x41] = 1;
    r[0x3a] = 0;
    party[1].as_mut().unwrap().hp = 50;
    assert!(field_item(&r, &party));
}
#[test]
fn field_effect_needs_a_valid_recipient() {
    let mut r = [0; 0x88];
    let mut u = crate::battle::Unit::default();
    u.ailments = 0x20;
    u.hp = 1;
    u.max_hp = 163;
    let mut roster = [Some(u)];
    r[0x3a] = 10;
    assert!(!field_effect(1, &r, &roster));
    r[0x23] = 3;
    r[0x29] = 2;
    assert!(field_effect(81, &r, &roster));
    roster[0].as_mut().unwrap().hp = 163;
    assert!(!field_effect(81, &r, &roster));
    r[0x3a] = 0;
    r[0x3c] = 31;
    assert!(field_effect(0, &r, &roster));
    r[0x3c] = 1;
    assert!(!field_effect(0, &r, &roster));
    roster[0].as_mut().unwrap().ailments = 2;
    assert!(field_effect(0, &r, &roster));
    assert!(field_effect(140, &r, &[]));
}
pub fn list(m: &Memory, camp: &crate::menu::Camp, recipes: &crate::dlc::Recipes) -> Option<List> {
    // In the field skill list L/R jumps straight to one user's skills.
    // The same status controller also owns its nested order editor.
    if camp.group == 2 && camp.state == 24 {
        let mut list = crate::status::party(m)?;
        if matches!(list.mode, crate::status::DEMON | crate::status::HERO) {
            list.mode = crate::status::QUICK;
        }
        return Some(list);
    }
    if camp.party_sheet() {
        return crate::status::party(m);
    }
    if camp.group == 8 && matches!(camp.state, 6 | 8) && camp.selected_unit < 3 {
        return crate::fusion::recommended(m, camp);
    }
    if camp.group == 7 && camp.state > 6 {
        return crate::database::read(m, camp.state);
    }
    let p = m.plain_read32(0x57f108)?;
    let cmd = camp.entries.get(camp.row as usize)?;
    match (cmd.id, camp.state) {
        (4, 72) => return crate::camp::partners(m),
        (28, 37) => return crate::camp::apps(m),
        _ => {}
    }
    if matches!(cmd.id, 46 | 47) && camp.state > 6 {
        return crate::fusion::book(m, cmd.id == 47);
    }
    if matches!(cmd.id, 29 | 30) && camp.state > 6 {
        return crate::journal::read(m);
    }
    if matches!(camp.group, 8 | 10 | 11) && camp.state > 6 {
        if let Some(list) = crate::fusion::list(m, recipes) {
            return Some(list);
        }
    }
    let (grid, ids, cap) = match (camp.state, cmd.id) {
        // Item, Relics and Key Items own different controllers. In
        // particular the two read-only lists never enter state 10.
        (10, 11) => (0, 0x21b0, 124),
        (15, 13) => (1, 0x22a8, 1000),
        (16, 14) => (2, 0x2a78, 120),
        (17, _) => (3, 0x1b70, 200),
        (29, 19..=25 | 72..=78) => {
            let i = usize::from(if cmd.id >= 72 {
                cmd.id - 72
            } else {
                cmd.id - 19
            });
            (
                5 + i as u32,
                [0x2b68, 0x2c58, 0x2d48, 0x2dac, 0x2e9c, 0x2f8c, 0x307c][i],
                if i == 2 { 50 } else { 120 },
            )
        }
        _ => return None,
    };
    let cursor = words::<0x64>(m, p.checked_add(0xc0 + 100 * grid)?)?;
    let start = word(&cursor, 0x24);
    let total = word(&cursor, 0x1c);
    let row = word(&cursor, 0x20);
    if total > cap || start > total || row >= 11 {
        return None;
    }
    // Use the cursor's window. The equipped row above a gear list
    // leaves fewer visible choices than in a regular item list.
    let visible = word(&cursor, 0x18);
    let len = (total - start).min(visible.min(11));
    let targets = matches!(grid, 0 | 3)
        .then(|| crate::menu::roster(m))
        .unwrap_or_default();
    let mut skills = Vec::new();
    let mut entries = Vec::new();
    for i in start..start + len {
        let e = if grid == 3 {
            let pair = words::<8>(m, p.checked_add(ids + 8 * i)?)?;
            let id = half(&pair, 0);
            let user = half(&pair, 4) as i16;
            let save = m.plain_read32(0x57f69c)?;
            let from = unit(m, save, user)?;
            let record = words::<0x88>(m, keyed(m, 4, id)?)?;
            let blocked = from.ailments & 2 != 0
                || (user >= 0
                    && (from.ailments & 0x400 != 0 || !crate::menu::bit(m, save + 0x5558, 0x401)))
                || !field_effect(id, &record, &targets);
            let cost = skill_cost(m, user, id).map(|n| n as u32);
            skills.push(SkillInfo {
                rank: skill_rank(m, user, id).unwrap_or_default(),
                cost,
                caster: Some(Caster {
                    portrait: from.portrait,
                    name: from.name,
                    ailments: from.ailments,
                    blocked,
                    short_mp: cost.is_some_and(|n| n > from.mp.into()),
                }),
            });
            Entry {
                id,
                name: skill_name(m, id),
                icon: skill_icon(m, id),
                ..Default::default()
            }
        } else {
            let a = p.checked_add(ids + 2 * i)?;
            let id = half(&words::<4>(m, a & !3)?, (a & 2) as usize);
            read_item(m, id, (grid == 0).then_some(targets.as_slice()))
                .map(|(item, _)| item)
                .unwrap_or_else(|| Entry {
                    marker: Default::default(),
                    id,
                    name: format!("#{id}"),
                    detail: String::new(),
                    icon: None,
                })
        };
        entries.push(e);
    }
    let mut heading = cmd.label().to_string();
    if grid >= 5 {
        if let Some(gear) = equipment(m) {
            let current = &gear[(grid - 5) as usize];
            heading = format!("{}   /   {}", cmd.label(), current.name);
            for item in &mut entries {
                if item.id == current.id {
                    item.name = format!("E  {}", item.name);
                }
            }
        }
    }
    Some(List {
        result_portrait: None,
        skills,
        learnable: Vec::new(),
        main_partner: None,
        partner_bio: None,
        other_skills: None,
        quantity: None,
        fitting: None,
        confirming: false,
        mode: camp.group,
        secondary: vec![],
        heading,
        row: row as u8,
        start: start as u16,
        total: total as u16,
        entries,
        help: crate::menu::help(m),
        ready: row < len && m.plain_read32(p + 0x20) == Some(if grid >= 5 { 3 } else { 1 }),
    })
}

fn keyed(m: &Memory, slot: u32, id: u16) -> Option<u32> {
    find(m, slot, 0, 32, id)
}
pub(crate) fn find(m: &Memory, slot: u32, section: u32, at: u32, id: u16) -> Option<u32> {
    let t = table(m, slot, section)?;
    if t.stride < at + 2 {
        return None;
    }
    let (mut lo, mut hi) = (0, t.count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let row = t.base + mid * t.stride;
        match (m.plain_read32(row + at)? as u16).cmp(&id) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => return Some(row),
        }
    }
    None
}
fn ranked_cost(r: &[u8; 0x88], rank: i8, hero: bool) -> i32 {
    let mut cost = i32::from(r[0x22]);
    // Player +1 is the first learned rank. The player-only reducer
    // skips that rank, ignores negative ranks and respects the lock bit.
    let rank = if hero {
        if word(r, 0x3c) & (1 << 29) != 0 {
            return cost;
        }
        rank.max(1) - 1
    } else {
        rank
    };
    let start = if rank >= 0 { 0x62 } else { 0x74 };
    for i in 0..usize::from(rank.unsigned_abs().min(9)) {
        let kind = r[start + i * 2];
        if kind == 0 {
            break;
        }
        if kind == 4 || (kind == 7 && !hero) {
            cost -= i32::from(rank.signum()) * i32::from(r[start + i * 2 + 1] as i8);
        }
    }
    cost
}

#[test]
fn hero_and_demon_costs_have_different_rank_origins() {
    let mut r = [0; 0x88];
    r[0x22] = 5;
    r[0x62..0x68].copy_from_slice(&[2, 5, 4, 1, 7, 2]);
    r[0x74..0x76].copy_from_slice(&[4, 1]);
    assert_eq!(ranked_cost(&r, 2, true), 5);
    assert_eq!(ranked_cost(&r, 3, true), 4);
    assert_eq!(ranked_cost(&r, 3, false), 2);
    assert_eq!(ranked_cost(&r, -1, false), 6);
    r[0x3f] = 0x20;
    assert_eq!(ranked_cost(&r, 3, true), 5);
}
fn learned_rank(m: &Memory, user: i16, id: u16) -> Option<i8> {
    let root = m.plain_read32(0x57f69c)?;
    let u = words::<0x4c>(m, crate::battle::unit_address(m, root, user)?)?;
    let rank = (0..8)
        .find(|i| half(&u, 0x34 + i * 2) == id)
        .map_or(0, |i| u[0x44 + i] as i8);
    Some(rank)
}
fn display_rank(raw: i8, hero: bool) -> i8 {
    if hero {
        raw.max(1) - 1
    } else {
        raw
    }
}
pub fn skill_rank(m: &Memory, user: i16, id: u16) -> Option<i8> {
    Some(display_rank(learned_rank(m, user, id)?, user == -1))
}
#[test]
fn affinity_marks_use_the_learned_level_or_signed_demon_rating() {
    assert_eq!(
        [2, 2, 1, 2, 1].map(|v| display_rank(v, true)),
        [1, 1, 0, 1, 0]
    );
    assert_eq!([-2, 0, 1].map(|v| display_rank(v, false)), [-2, 0, 1]);
}
pub fn teaching_skill(m: &Memory, user: i16, id: u16, boost: bool) -> Option<SkillInfo> {
    let data = words::<0x88>(m, keyed(m, 4, id)?)?;
    let mut rank = learned_rank(m, user, id)?;
    if user == -1 && boost {
        rank = rank.max(1).saturating_add(1);
    }
    Some(SkillInfo {
        rank: display_rank(rank, user == -1),
        cost: if data[0x22] == 0 {
            None
        } else {
            Some(adjusted_cost(m, id, &data, rank, user == -1)? as u32)
        },
        caster: None,
    })
}
pub fn skill_cost(m: &Memory, user: i16, id: u16) -> Option<i32> {
    let r = words::<0x88>(m, keyed(m, 4, id)?)?;
    adjusted_cost(m, id, &r, learned_rank(m, user, id)?, user == -1)
}

// The result has no stock slot yet. Its species sets the affinity for
// each inherited skill, including those currently in the parents' list.
pub fn preview_skill(m: &Memory, species: u16, id: u16) -> Option<SkillInfo> {
    if id == 0 || id >= 401 {
        return None;
    }
    let r = words::<0x88>(m, keyed(m, 4, id)?)?;
    let data = crate::battle::demon_record(m, species)?;
    let affinities = words::<20>(m, data.checked_add(0xa0)?)?;
    let rank = *affinities.get(usize::from(r[0x26]))? as i8;
    Some(SkillInfo {
        rank,
        cost: if r[0x22] == 0 {
            None
        } else {
            Some(adjusted_cost(m, id, &r, rank, false)? as u32)
        },
        caster: None,
    })
}
fn adjusted_cost(m: &Memory, id: u16, r: &[u8; 0x88], rank: i8, hero: bool) -> Option<i32> {
    let mut cost = ranked_cost(r, rank, hero);
    if !hero {
        let root = m.plain_read32(0x57f69c)?;
        let bits = m.plain_read32(root.checked_add(0x2d68)?)?;
        for i in 12..16 {
            if bits & (1 << i) != 0 {
                cost = cost.saturating_sub(m.plain_read32(keyed(m, 11, i)? + 0x38)? as i32);
            }
        }
    }
    Some(crate::mods::logic::cost(id, cost.max(1)))
}
pub fn base_cost(m: &Memory, id: u16) -> Option<u8> {
    let r = words::<36>(m, keyed(m, 4, id)?)?;
    Some(r[0x22])
}

pub const MIKADO: u8 = 165;
// A visit to a district builds a filtered array of MikadoTable records.
// Story progress can replace a destination without moving its row.
pub fn mikado(m: &Memory) -> Option<List> {
    let task = m.plain_read32(0x588014)?;
    let p = word(&words::<12>(m, task)?, 8);
    let cursor = words::<40>(m, p.checked_add(0x28)?)?;
    if word(&cursor, 0) != 5 {
        return None;
    }
    let count = m.plain_read32(p.checked_add(0x884)?)?;
    let row = word(&cursor, 0x24);
    if count > 10 || row >= count {
        return None;
    }
    let mut entries = Vec::with_capacity(count as usize);
    let mut help = Vec::new();
    for i in 0..count {
        let record = m.plain_read32(p.checked_add(0x888 + 4 * i)?)?;
        let r = words::<0xd0>(m, record)?;
        let name = text(&m.text_codec, &r[..32]);
        if name.is_empty() {
            return None;
        }
        if row == i {
            help.push(text(&m.text_codec, &r[0x80..]));
        }
        entries.push(Entry {
            id: half(&r, 0x5a),
            name,
            icon: Some(r[0x21]),
            ..Default::default()
        });
    }
    Some(List {
        mode: MIKADO,
        row: row as u8,
        total: count as u16,
        entries,
        help,
        ready: true,
        ..Default::default()
    })
}

pub const TERMINAL: u8 = 154;
pub fn terminal(m: &Memory) -> Option<List> {
    let p = m.plain_read32(0x56fd30)?;
    let task = words::<20>(m, p)?;
    if task[4] != 0 || word(&task, 0x10) != 4 || task[9] >= 22 {
        return None;
    }
    // The terminal's unlocked destinations and the displayed commands have
    // different orderings. Keep the command controller's cursor and order.
    let mut list = sort_menu(m)?;
    let origin = words::<60>(m, 0x56fd38 + u32::from(task[9]) * 60)?;
    list.mode = TERMINAL;
    list.heading = text(&m.text_codec, &origin[7..]);
    Some(list)
}

// The dungeon teleporter shares the command grid with terminals and
// sorting, but has no terminal task. The controller omits the current
// location, so never derive the row from a passage or map number.
fn is_teleport_grid(kind: u8, keys: &[u8]) -> bool {
    kind == 3 && !keys.is_empty() && keys.iter().all(|&id| matches!(id, 78..=88 | 90))
}

#[test]
fn teleport_grid_excludes_sorting_and_the_allies_command() {
    assert!(is_teleport_grid(3, &[78, 80, 81, 82]));
    assert!(is_teleport_grid(3, &[79]));
    assert!(!is_teleport_grid(3, &[]));
    assert!(!is_teleport_grid(2, &[78, 80]));
    assert!(!is_teleport_grid(3, &[78, 89]));
    assert!(!is_teleport_grid(3, &[77, 78]));
}

pub fn teleporter(m: &Memory) -> Option<List> {
    let grid = command_grid(m)?;
    let n = word(&grid, 0x10) as usize;
    if n > 20 || !is_teleport_grid(grid[10], &grid[0x14..0x14 + n]) {
        return None;
    }
    let mut list = command_list(m, &grid)?;
    list.mode = TERMINAL;
    list.heading = crate::i18n::DESTINATION.into();
    Some(list)
}

pub fn sort_menu(m: &Memory) -> Option<List> {
    command_list(m, &command_grid(m)?)
}

fn command_grid(m: &Memory) -> Option<[u8; 0xb0]> {
    let ptr = m.plain_read32(0x57f280)?;
    let work = words::<0xb0>(m, ptr.checked_add(0x744)?)?;
    let state = word(&work, 0);
    if !(1..=3).contains(&state) {
        return None;
    }
    Some(work)
}

fn command_list(m: &Memory, work: &[u8; 0xb0]) -> Option<List> {
    let n = word(work, 0x10) as usize;
    let row = word(work, 0x64) as usize;
    let start = word(work, 0x68) as usize;
    if n > 20 || start >= n || row >= n - start {
        return None;
    }
    let t = table(m, 0x38, 0)?;
    if !matches!(t.stride, 0x68 | 0x72) {
        return None;
    }
    let mut entries = vec![];
    for &key in &work[0x14 + start..0x14 + n.min(start + if work[10] == 2 { 10 } else { 9 })] {
        let mut name = None;
        for i in 0..t.count.min(256) {
            let p = t.base + i * t.stride;
            let raw = words::<28>(m, p & !3)?;
            let offset = (p & 3) as usize;
            if half(&raw, offset) == u16::from(key) {
                name = Some(text(&m.text_codec, &raw[offset + 2..offset + 24]));
                break;
            }
        }
        entries.push(Entry {
            id: key as u16,
            name: name.unwrap_or_else(|| format!("#{key}")),
            ..Default::default()
        });
    }
    Some(List {
        mode: 106,
        heading: crate::i18n::SORT.into(),
        row: row as u8,
        start: start as u16,
        total: n as u16,
        entries,
        ready: word(work, 0) == 2,
        help: crate::menu::help(m),
        ..Default::default()
    })
}
