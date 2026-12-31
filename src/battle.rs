//! Battle UI state from the active command object and the live player/stock records.
use crate::{
    data::{half, table, text},
    game::{word, words},
};
use serde::Serialize;
use zakuro_core::memory::Memory;

// The enemy's skill and profile records are populated even when they
// are hidden. Mirror the status controller's collection test (0x26264c),
// including variants sharing a compendium entry.
fn known_enemy(m: &Memory, id: u16) -> Option<bool> {
    if id == 0 || id > 0x500 {
        return Some(false);
    }
    let r = crate::inventory::find(m, 0, 1, 0, id)?;
    if m.plain_read32(r + 0x14)? & 0x10000 == 0 {
        return Some(false);
    }
    let save = m.plain_read32(0x57f69c)?;
    let related = words::<8>(m, r + 0x80)?;
    let ids = [id, half(&related, 0), half(&related, 2), half(&related, 4)];
    for n in ids {
        if (1..=0x500).contains(&n)
            && m.plain_read32(save.checked_add(0x5f20 + u32::from(n) * 80)?)? & 0x20000 != 0
        {
            return Some(true);
        }
    }
    Some(false)
}
pub fn analysis_tab(m: &Memory) -> Option<crate::inventory::List> {
    let status = m.plain_read32(0x588fe8)?;
    let key = m.plain_read32(status.checked_add(0x598)?)?;
    let tab = (key >> 16) as u16;
    // The controller uses tab 2 for the empty skill sheet. Tab 3
    // owns the skill cursor and can still contain masked entries.
    if tab == 2 {
        return Some(crate::database::grid(
            crate::database::SKILLS,
            crate::i18n::SKILLS,
            0,
            0,
            0,
        ));
    }
    if !matches!(tab, 3 | 5) {
        return None;
    }
    let state = m.plain_read32(0x588fd4)?;
    let field = m.plain_read32(state.checked_add(0x2014)?)? >> 24;
    let id = m.plain_read32(state.checked_add(0x1390)?)? as u16;
    if matches!(field, 14 | 16) || (field == 7 && !known_enemy(m, id).unwrap_or(false)) {
        use crate::database::{grid, profile, SKILLS};
        let mut list = if tab == 5 {
            profile(m, key as u16, crate::i18n::PROFILE, 0, 0)
        } else {
            let total = m.plain_read32(status.checked_add(0x608)?)?.clamp(1, 8);
            let row = m.plain_read32(status.checked_add(0x60c)?)?.min(total - 1);
            grid(SKILLS, crate::i18n::SKILLS, total, 0, row)
        };
        list.entries = (0..list.total)
            .map(|_| crate::inventory::Entry {
                name: "???".into(),
                ..Default::default()
            })
            .collect();
        return Some(list);
    }
    crate::database::status_tab(m, status, tab)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Unit {
    pub name: String,
    pub id: u16,
    pub portrait: u16,
    pub level: u16,
    pub hp: u16,
    pub max_hp: u16,
    pub mp: u16,
    pub max_mp: u16,
    pub ailments: u16,
    pub skills: Vec<u16>,
}

impl Unit {
    // A demon blown away in battle still occupies stock with its saved HP.
    pub fn lost(&self) -> bool {
        self.id != 0 && self.ailments & (1 << 10) != 0
    }
}

// Status portraits use the model field, not the demon id. Slot zero is the player.
pub fn demon_model(m: &Memory, id: u16) -> Option<u16> {
    Some(m.plain_read32(demon_record(m, id)? + 0x9c)? as u16)
}
// Portrait key zero is reserved for the player. Enemy texture numbers start at zero.
pub(crate) fn portrait_key(m: &Memory, id: u16) -> Option<u16> {
    demon_model(m, id)?.checked_add(1)
}
pub fn demon_record(m: &Memory, id: u16) -> Option<u32> {
    // The base bank retains placeholder level and race even when its model is valid.
    if let Some(p) = crate::dlc::record(m, 0x35c, 0xb4, 0, id) {
        return Some(p);
    }
    let t = table(m, 0, 0)?;
    if t.stride != 0xb4 {
        return None;
    }
    let mut low = 0;
    let mut high = t.count;
    while low < high {
        let mid = low + (high - low) / 2;
        let row = t.base + mid * t.stride;
        match (m.plain_read32(row)? as u16).cmp(&id) {
            std::cmp::Ordering::Equal => return Some(row),
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Less => low = mid + 1,
        }
    }
    None
}
pub fn demon_name(m: &Memory, id: u16) -> Option<String> {
    if let Some(name) = crate::dlc::demon_name(m, id) {
        return Some(name);
    }
    let t = table(m, 1, 1)?;
    if t.stride != 32 || id as u32 >= t.count {
        return None;
    }
    let s = text(
        &m.text_codec,
        &words::<32>(m, t.base + t.stride * id as u32)?,
    );
    (!s.is_empty()).then_some(s)
}
pub fn skill_name(m: &Memory, id: u16) -> String {
    if let Some(name) = crate::dlc::skill_name(m, id) {
        return name;
    }
    let p = m.plain_read32(0x57f7d4 + id as u32 * 4).unwrap_or(0);
    let s = words::<68>(m, p & !3)
        .map(|bytes| text(&m.text_codec, &bytes[(p & 3) as usize..]))
        .unwrap_or_default();
    if s.is_empty() {
        crate::i18n::skill(id)
    } else {
        s
    }
}
// During a double party battle, the three allies replace the active
// stock records. Flynn has his own live record outside the save.
const FLYNN_SLOT: i16 = -2;
pub(crate) fn unit_address(m: &Memory, root: u32, index: i16) -> Option<u32> {
    match index {
        FLYNN_SLOT => m.plain_read32(0x573934).filter(|&ptr| ptr != 0),
        -1 => root.checked_add(0x90),
        0..=23 => root.checked_add(0xf4 + index as u32 * 0x12c),
        _ => None,
    }
}

pub fn unit(m: &Memory, root: u32, index: i16) -> Option<Unit> {
    let hero = index == -1;
    let at = unit_address(m, root, index)?;
    let s = words::<0x68>(m, at)?;
    let id = if hero { 0 } else { half(&s, 0x62) };
    let level = half(&s, if hero { 0x62 } else { 0x64 });
    if (!hero && id == 0) || !(1..=999).contains(&level) {
        return None;
    }
    Some(Unit {
        name: if hero {
            text(&m.text_codec, &s[0x4c..0x5e])
        } else {
            demon_name(m, id).unwrap_or_else(|| format!("#{id}"))
        },
        level,
        id,
        portrait: if hero {
            0
        } else {
            portrait_key(m, id).unwrap_or(u16::MAX)
        },
        hp: half(&s, 0x2a),
        max_hp: half(&s, 0x1c).max(half(&s, 0x0e)),
        mp: half(&s, 0x2c),
        max_mp: half(&s, 0x1e).max(half(&s, 0x10)),
        ailments: half(&s, if hero { 0x5e } else { 0x60 }),
        skills: (0..8)
            .map(|i| half(&s, 0x34 + i * 2))
            .filter(|id| *id != 0 && *id != 0xffff)
            .collect(),
    })
}

// A horde is a single enemy. Its battle controller supplies five face atlas
// indices in display order, including repeats, independently of the field model.
fn horde_icons(record: &[u8; 20]) -> Option<[u16; 5]> {
    if word(record, 0) == 0 {
        return None;
    }
    let icons = std::array::from_fn(|i| half(record, 8 + 2 * i));
    icons.iter().all(|&id| id < 640).then_some(icons)
}

fn horde(m: &Memory, id: u16) -> Option<[u16; 5]> {
    if m.plain_read32(demon_record(m, id)?)? >> 16 != 0x37 {
        return None;
    }
    let battle = m.plain_read32(0x573920)?;
    horde_icons(&words(m, battle.checked_add(0x1ec0)?)?)
}

#[derive(Debug, PartialEq, Eq)]
enum ScoutResource {
    Macca,
    Item(u16),
}

fn scout_resource(prompt: u32, kind: u32, value: u32) -> Option<ScoutResource> {
    // Prompt 2 deliberately hides what the demon wants. Prompt 3
    // still shows the holding, even though the player has none.
    match (prompt, kind) {
        (1 | 3, 1 | 7) if value > 0 => Some(ScoutResource::Item(value.try_into().ok()?)),
        (1 | 3, 2) => Some(ScoutResource::Macca),
        _ => None,
    }
}

// During Scout the message text names the price on the main screen.
// The separate "talk" task identifies which holding to show alongside it.
// The script keeps its previous request in memory between prompts.
fn holding(m: &Memory, root: u32) -> Option<crate::inventory::Entry> {
    let task = m.plain_read32(0x588e38)?;
    if m.plain_read32(task)? != u32::from_le_bytes(*b"talk") {
        return None;
    }
    let offer = m.plain_read32(task.checked_add(0xe8)?)?;
    if offer == 0 {
        return None;
    }
    // +4 is overloaded. It can hold an item ID, the price in Macca or
    // an HP/MP cost. Check both the live and scripted request.
    let request = words::<16>(m, offer)?;
    let active = words::<8>(m, offer.checked_add(0x298)?)?;
    let kind = m.plain_read32(offer.checked_add(0x7c)?)?;
    if word(&request, 0) == 0 || kind != word(&active, 4) || word(&request, 4) != word(&active, 0) {
        return None;
    }
    match scout_resource(word(&request, 12), kind, word(&request, 4))? {
        ScoutResource::Item(id) => return crate::inventory::item(m, id),
        ScoutResource::Macca => {}
    }
    Some(crate::inventory::Entry {
        name: crate::i18n::MACCA.into(),
        detail: m.plain_read32(root.checked_add(0x8c)?)?.to_string(),
        ..Default::default()
    })
}

/// The lower battle HUD has separate pools for numbers and callouts.
/// A miss has no number, and a weakness can accompany a critical hit.
#[derive(Debug, PartialEq, Eq, Serialize, Clone, Copy)]
pub enum HitKind {
    Critical,
    Weak,
    Block,
    Miss,
}
#[derive(Debug, PartialEq, Eq, Serialize, Clone, Copy)]
pub struct Callout {
    pub kind: HitKind,
    pub alpha: u8,
    pub scale: u8,
}
pub type Callouts = [[Option<Callout>; 2]; 5];

// USA v2 0x4aa1e8 checks the active byte of each 0xa0-byte sprite.
// The next byte belongs to the upper screen. Retired slots keep their
// coordinates and art IDs, including after the following attack begins.
fn callout(sprite: &[u8]) -> Option<(usize, Callout)> {
    if word(sprite, 0) != 13 || half(sprite, 0x98) != 1 {
        return None;
    }
    let kind = match (word(sprite, 4), word(sprite, 8)) {
        (u32::MAX, 15) => HitKind::Critical,
        (1007, u32::MAX) => HitKind::Weak,
        (1008, u32::MAX) => HitKind::Block,
        (1009, u32::MAX) => HitKind::Miss,
        _ => return None,
    };
    // 0x4aace8 anchors at the centre of a 79px card. For a second
    // label the game moves the anchor 22px left and 13px up.
    let scalar = |offset| f32::from_bits(word(sprite, offset));
    let slot = match (scalar(0x8c), scalar(0x90)) {
        (x, y) if (0.0..316.0).contains(&x) && (90.0..=120.0).contains(&y) => x as usize / 79,
        (x, y) if (80.0..=120.0).contains(&x) && (185.0..=210.0).contains(&y) => 4,
        _ => return None,
    };
    let alpha = scalar(0x20);
    let scale = scalar(0x24);
    if !(0.0..=1.0).contains(&alpha) || alpha == 0.0 || !(1.0..=2.0).contains(&scale) {
        return None;
    }
    Some((
        slot,
        Callout {
            kind,
            alpha: (alpha * 255.).round() as u8,
            scale: (scale * 100.).round() as u8,
        },
    ))
}

fn callouts(m: &Memory, hud: u32) -> Callouts {
    let mut marks = Callouts::default();
    for i in 0..16 {
        let Some(ptr) = hud.checked_add(0xb5b4 + 0xa0 * i) else {
            break;
        };
        if ptr
            .checked_add(0x98)
            .and_then(|p| m.plain_read32(p))
            .map(|v| v as u16)
            != Some(1)
        {
            continue;
        }
        if let Some((slot, mark)) = words::<0x9c>(m, ptr).and_then(|data| callout(&data)) {
            marks[slot][usize::from(mark.kind == HitKind::Weak)] = Some(mark);
        }
    }
    marks
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Skill,
    Item,
    Talk,
    Swap,
    Flee,
    Fusion,
    Next,
    Flynn,
}

impl Command {
    pub fn label(self) -> &'static str {
        use crate::i18n;
        match self {
            Self::Skill => i18n::SKILL_LABEL,
            Self::Item => i18n::ITEM_LABEL,
            Self::Talk => i18n::TALK_LABEL,
            Self::Swap => i18n::SWAP,
            Self::Flee => i18n::FLEE,
            Self::Fusion => i18n::FUSION,
            Self::Next => i18n::NEXT,
            Self::Flynn => i18n::FLYNN,
        }
    }

    // A demon can lose Swap when the hunter falls. The controller
    // retains the same compact strip while the skill list is open.
    fn strip(actor: usize, count: u32, fusion: bool, samurai: bool) -> &'static [Self] {
        use Command::*;
        match (actor, count) {
            (0..=3, 3) if samurai => &[Skill, Item, Next],
            // Virtual battles remove Talk. In the item challenge the
            // borrowed demons have the same five actions as the hunter.
            (0..=3, 5) => &[Skill, Item, Swap, Flee, Next],
            (0, 6) => &[Skill, Item, Talk, Swap, Flee, Next],
            // Both Fusion Lite and Flynn independently add a tile.
            // Flynn follows Next, whereas Fusion goes before it.
            (0, 7) if !fusion => &[Skill, Item, Talk, Swap, Flee, Next, Flynn],
            (0, 7) => &[Skill, Item, Talk, Swap, Flee, Fusion, Next],
            (0, 8) => &[Skill, Item, Talk, Swap, Flee, Fusion, Next, Flynn],
            (1..=3, 4) => &[Skill, Swap, Flee, Next],
            (1..=3, 3) => &[Skill, Flee, Next],
            _ => &[],
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Battle {
    #[serde(skip)]
    pub commands: &'static [Command],
    #[serde(skip)]
    pub command_row: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holding: Option<crate::inventory::Entry>,
    pub mode: u8,
    pub actor: u8,
    pub party: [Option<Unit>; 4],
    pub partner: Option<Unit>,
    pub partner_line: bool,
    pub order: [Option<u8>; 4],
    pub assist: u8,
    pub impacts: [i32; 5],
    pub spent_mp: u16,
    pub callouts: Callouts,
    pub rows: Vec<String>,
    pub icons: Vec<Option<u8>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affinities: Vec<i8>,
    pub skill_start: u8,
    pub row: u8,
    pub cost: u32,
    pub sealed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub item_counts: Vec<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<(crate::inventory::Entry, u16)>,
    pub skill: Option<String>,
    pub skill_icon: Option<u8>,
    pub skill_rank: i8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Option<u16>>,
    pub enemy_targets: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horde: Option<[u16; 5]>,
    pub offset: u16,
    pub total: u16,
}
// The battle controller retains pre-hit HP and MP separately from the save.
// Its five effect slots include the partner. The displayed amount can
// exceed remaining health on a lethal hit or the healing cap.
fn impact(old: u16, new: u16, shown: u32) -> i32 {
    if old == u16::MAX || !(1..=99999).contains(&shown) {
        return 0;
    }
    match old.cmp(&new) {
        std::cmp::Ordering::Greater => -(shown as i32),
        std::cmp::Ordering::Less => shown as i32,
        std::cmp::Ordering::Equal => 0,
    }
}
fn hit_amount(fx: &[u8], i: usize, u: &Unit) -> i32 {
    // Each effect slot has separate HP and MP banks. MP also changes
    // on normal casts, which must not generate a damage number.
    match fx[0x4d + i] {
        0 => impact(half(fx, 0x11a + i * 2), u.hp, word(fx, 12 + i * 4)),
        1 => impact(half(fx, 0x124 + i * 2), u.mp, word(fx, 0x20 + i * 4)),
        _ => 0,
    }
}

struct ItemWindow {
    start: u32,
    visible: u32,
    row: u32,
    total: u32,
}
impl ItemWindow {
    fn read(grid: &[u8]) -> Option<Self> {
        let start = word(grid, 0x24);
        let total = word(grid, 0x1c);
        if total > 124 || start >= total {
            return None;
        }
        let visible = word(grid, 0x18).min(10).min(total - start);
        let row = word(grid, 0x20);
        (row < visible).then_some(Self {
            start,
            visible,
            row,
            total,
        })
    }

    // This grid persists across actors. The same command index can
    // mean Item, Swap or Flee, depending on the live strip.
    fn target(grid: &[u8], mode: u8, command: Option<Command>) -> Option<u32> {
        if command != Some(Command::Item) || !matches!(mode, 19 | 34 | 35) {
            return None;
        }
        let win = Self::read(grid)?;
        Some(win.start + win.row)
    }
}
fn partner(m: &Memory, save: u32, id: u16) -> Option<Unit> {
    if id == 0 || id == u16::MAX {
        return None;
    }
    for i in 0..12 {
        let ptr = save.checked_add(0x1e68 + i * 0x134)?;
        if u32::from(id) != m.plain_read32(ptr.checked_add(0x60)?)? >> 16 {
            continue;
        }
        let s = words::<0x68>(m, ptr)?;
        let max_hp = half(&s, 0x0e).max(half(&s, 0x1c));
        if max_hp == 0 {
            return None;
        }
        return Some(Unit {
            name: demon_name(m, id)?,
            id,
            level: half(&s, 0x64),
            hp: half(&s, 0x2a),
            max_hp,
            ..Default::default()
        });
    }
    None
}
// Only slot zero can refer to a leader. Some scripted battles mark
// a fallen demon with -1 instead of the usual -4, even during dialogue.
fn party_slot(slot: usize, index: i16) -> Option<i16> {
    match index {
        -1 | FLYNN_SLOT if slot == 0 => Some(index),
        stock @ 0..=23 => Some(stock),
        _ => None,
    }
}

// The HUD caches the last turn queue as ranks indexed by party slot
// (0x4a9b50). During a phase change it clears all four ranks to -1.
fn turn_order(ranks: [u16; 4]) -> [Option<u8>; 4] {
    let mut seen = 0;
    for rank in ranks {
        if rank == u16::MAX {
            continue;
        }
        if rank >= 4 || seen & (1 << rank) != 0 {
            return [None; 4];
        }
        seen |= 1 << rank;
    }
    ranks.map(|rank| (rank < 4).then_some(rank as u8))
}

// The battle controller has its own packed, per-actor ability list.
// Passive skills stay in the save and have no row in this menu.
fn skill_cursor(grid: &[u8]) -> (u32, u32) {
    // +0x10 is the visible count, capped at six. The command list and
    // targeting preview need the total and the absolute row, including Shoot.
    (
        word(grid, 0x1c),
        word(grid, 0x20).saturating_add(word(grid, 0x24)),
    )
}
// The native list accepts single up/down events. Anchor at the row
// immediately before the destination, so the guest performs the final step
// itself. Only the live cursor and its scroll offset are changed.
pub fn seek_skill(m: &mut Memory, command: u32, row: u8, count: u8, target: u8) {
    let Some(p) = command.checked_add(0x3800 + 0x24c) else {
        return;
    };
    let Some(grid) = words::<0x28>(m, p) else {
        return;
    };
    if skill_cursor(&grid) != (u32::from(count), u32::from(row))
        || target >= count
        || !m.is_writable(p + 0x20, 8)
    {
        return;
    }
    let Some((relative, offset)) =
        skill_anchor(row, count, target, word(&grid, 0x10), word(&grid, 0x24))
    else {
        return;
    };
    m.write_bytes(p + 0x20, &relative.to_le_bytes());
    m.write_bytes(p + 0x24, &offset.to_le_bytes());
}

fn skill_anchor(row: u8, count: u8, target: u8, visible: u32, start: u32) -> Option<(u32, u32)> {
    if row >= count
        || target >= count
        || target.abs_diff(row) < 2
        || !(1..=6).contains(&visible)
        || visible > u32::from(count)
    {
        return None;
    }
    let dest = u32::from(target);
    let pos = if target > row { dest - 1 } else { dest + 1 };
    let offset = start.clamp(
        (pos + 1).saturating_sub(visible),
        pos.min(u32::from(count) - visible),
    );
    Some((pos - offset, offset))
}
// Flynn has a separate one-row cursor. The ordinary ability grid stays
// populated, even when the player is looking at the joint attack.
fn joint_skill(grid: &[u8], command: Option<Command>) -> Option<u16> {
    if command != Some(Command::Flynn) || skill_cursor(&grid[0x28..]) != (1, 0) {
        return None;
    }
    let id = half(grid, 0x64);
    (1..401).contains(&id).then_some(id)
}
fn command_skills(slots: &[u8; 16], count: u32, hero: bool) -> Option<(bool, Vec<u16>)> {
    let ids: Vec<_> = (0..8)
        .map(|i| half(slots, 2 * i))
        .take_while(|&id| id != 0 && id != u16::MAX)
        .collect();
    match count.checked_sub(ids.len() as u32)? {
        1 => Some((false, ids)),
        2 if hero => Some((true, ids)),
        _ => None,
    }
}

impl Battle {
    pub fn targets_party(&self) -> bool {
        matches!(self.mode, 22 | 34 | 45)
    }
    // The selector closes before the diamonds fade. The subsequent damage
    // numbers can occupy the same space, including the leftmost opponent.
    // Keep the layout through this actor's cast. A reflected hit, a counter
    // or a party callout needs the full panel again, unlike the MP debit.
    pub fn follow_attack(&mut self, previous: &Self) {
        if self.actor != previous.actor || previous.enemy_targets == 0 {
            return;
        }
        let confirming = self.mode == 28 && matches!(previous.mode, 19 | 28);
        let casting = self.mode == 29 && matches!(previous.mode, 19 | 28 | 29);
        if (confirming || casting)
            && self.impacts == [0; 5]
            && self.callouts.iter().flatten().all(Option::is_none)
        {
            self.enemy_targets = previous.enemy_targets;
        }
    }
    // The effect bank publishes the exact MP debit with the same lifetime
    // as a hit. The lower screen lights the caster, without a damage number.
    fn record_effect(&mut self, i: usize, bank: u8, amount: i32) {
        if self.mode == 29 && i == usize::from(self.actor) && bank == 1 && amount < 0 {
            self.spent_mp = amount.unsigned_abs().min(u32::from(u16::MAX)) as u16;
        } else {
            self.impacts[i] = amount;
        }
    }
    // These confirmations have no movable cursor. The controller fixes
    // the recipient to the living party (35) or just the caster (36).
    pub fn fixed_target(&self, slot: usize) -> bool {
        (self.mode == 35 || self.mode == 36 && usize::from(self.actor) == slot)
            && self
                .party
                .get(slot)
                .is_some_and(|u| u.as_ref().is_some_and(|u| u.hp != 0))
    }
    pub fn party_focus(&self) -> Option<usize> {
        // The portrait follows the ally cursor, even when the acting
        // demon occupies a different slot. Never highlight the caster
        // as a fallback for an empty summon slot.
        if self.rows.is_empty() {
            return None;
        }
        let index = if self.targets_party() {
            self.row
        } else {
            self.actor
        } as usize;
        self.party.get(index)?.as_ref().map(|_| index)
    }
    pub fn visible(&self) -> bool {
        !self.rows.is_empty()
            || (self.party.iter().any(Option::is_some)
                && matches!(self.mode, 1..=25 | 28..=32 | 34..=36 | 40 | 41 | 45..=48))
    }
    fn read_effects(&mut self, m: &Memory, save: u32, samurai: bool) -> Option<()> {
        let hud = m.plain_read32(0x57a9c8)?;
        // The partner's subtitle fades on its own clock. The first
        // command can be ready while this layer is still fully opaque.
        self.partner_line = matches!(self.mode, 1 | 8)
            && m.plain_read32(hud.checked_add(0x2588)?)
                .is_some_and(|a| (1..=1f32.to_bits()).contains(&a));
        if let Some(ids) = words::<8>(m, hud.checked_add(0x74fc)?) {
            self.order = turn_order(std::array::from_fn(|i| half(&ids, i * 2)));
        }
        let fx = words::<0x158>(m, hud.checked_add(0x699c)?)?;
        self.callouts = callouts(m, hud);
        // The partner ID and assist meter remain set during Flynn's turn.
        if !samurai {
            self.partner = partner(m, save, half(&fx, 0x154));
            // Only the low halfword counts lit segments. The upper
            // halfword is a transition code, including 11 on reset.
            self.assist = m
                .plain_read32(hud.checked_add(0x7460)?)
                .map(|n| n as u16)
                .filter(|&n| n <= 8)
                .unwrap_or_default() as u8;
        }
        for i in 0..5 {
            let slot = if i == self.party.len() {
                &self.partner
            } else {
                &self.party[i]
            };
            if let Some(u) = slot.as_ref().filter(|_| fx[i] != 0) {
                self.record_effect(i, fx[0x4d + i], hit_amount(&fx, i, u));
            }
        }
        Some(())
    }

    // In phase 46 stock already belongs to the incoming team, while the
    // four slot indices still describe the outgoing one. Only its panel
    // survives the fade. Commands, hit effects and targets do not.
    fn outgoing(previous: &Self) -> Self {
        Self {
            mode: 46,
            actor: u8::MAX,
            party: previous.party.clone(),
            partner: previous.partner.clone(),
            assist: previous.assist,
            order: previous.order,
            ..Default::default()
        }
    }
    pub fn read(m: &Memory, ptr: u32, previous: Option<&Self>) -> Option<Self> {
        let root = m.plain_read32(0x57f69c)?;
        // The target party cursor lies beyond the fourth list, at +0x424.
        let cmd = words::<{ 0x3dc + 0x48 + 4 }>(m, ptr.checked_add(0x3800)?)?;
        let raw = words::<8>(m, ptr.checked_add(0x4210)?)?;
        let slots: [_; 4] = std::array::from_fn(|i| party_slot(i, half(&raw, i * 2) as i16));
        // During an ambush the actor is -1 until our first opportunity
        // to act. Slots and damage effects are already valid at that point.
        let actor = match word(&cmd, 0x90) {
            u32::MAX => u8::MAX as usize,
            n @ 0..=4 => n as usize,
            _ => return None,
        };
        let mode = u8::try_from(word(&cmd, 0x7c)).ok()?;
        if mode == 46 {
            return previous.map(Self::outgoing);
        }
        if mode > 80 {
            return None;
        }
        let party = slots.map(|index| index.and_then(|i| unit(m, root, i)));
        let mut b = Battle {
            mode,
            actor: actor as u8,
            party,
            ..Default::default()
        };
        let samurai = slots[0] == Some(FLYNN_SLOT);
        b.read_effects(m, root, samurai);
        if mode == 29 {
            b.holding = holding(m, root);
        }
        // The fifth actor is the partner. The command object keeps this
        // index throughout the subsequent enemy phase, with no input grid.
        if actor >= 4 {
            return Some(b);
        }
        let list = &cmd[0xbc + actor * 100..];
        let count = word(list, 0x38);
        let command_row = word(list, 0x48);
        let fusion =
            actor == 0 && count == 7 && crate::menu::bit(m, root.checked_add(0x2d68)?, 131);
        let commands = Command::strip(actor, count, fusion, samurai);
        let command = commands.get(command_row as usize).copied();
        if matches!(mode, 1 | 8) {
            b.commands = commands;
            b.command_row = command_row as u8;
        }
        let grid = &cmd[0x24c..];
        let (skill_count, selected) = skill_cursor(grid);
        // Preview and target confirmation share a four-word MP delta
        // array, indexed by the acting party member.
        let pending_cost = || {
            let delta = m.plain_read32(ptr.checked_add(0x3c98 + 4 * actor as u32)?)? as i32;
            (-9999..0).contains(&delta).then_some(delta.unsigned_abs())
        };
        let items = &cmd[0x314..];
        let item_at = |i: u32| {
            let addr = ptr.checked_add(0x3ca8 + i * 2)?;
            let id = half(&words::<4>(m, addr & !3)?, (addr & 2) as usize);
            crate::inventory::read_item(m, id, None)
        };
        b.item = ItemWindow::target(items, mode, command).and_then(item_at);
        let skills = || {
            let raw = words::<16>(m, ptr.checked_add(0x3c44 + 16 * actor as u32)?)?;
            let (gun, ids) = command_skills(&raw, skill_count, actor == 0)?;
            let mut rows = vec![crate::i18n::ATTACK.to_owned()];
            if gun {
                rows.push(crate::i18n::SHOOT.into());
            }
            rows.extend(ids.iter().map(|&id| skill_name(m, id)));
            Some((rows, ids, gun))
        };
        let joint = || {
            // The joint grid begins at command + 0x3db4. The skill
            // immediately following it belongs to the current route.
            let grid = words::<0x68>(m, ptr.checked_add(0x3db4)?)?;
            let id = joint_skill(&grid, command)?;
            // The ordinary pending MP array is empty while targeting
            // a joint attack. Both views use the joint skill record.
            let cost = crate::inventory::skill_cost(m, -1, id)?.max(0) as u32;
            Some((skill_name(m, id), crate::inventory::skill_icon(m, id), cost))
        };
        match mode {
            1 => {
                b.row = b.command_row;
                b.rows = b
                    .commands
                    .iter()
                    .map(|cmd| cmd.label().to_owned())
                    .collect();
            }
            4 => {
                // The Enemy / Demon picker reuses the game's sort list.
                if let Some(picker) = crate::inventory::sort_menu(m) {
                    b.row = picker.row;
                    b.rows = picker.entries.into_iter().map(|e| e.name).collect();
                }
            }
            8 if command == Some(Command::Flynn) => {
                if let Some((name, icon, cost)) = joint() {
                    b.rows.push(name);
                    b.icons.push(icon);
                    b.cost = cost;
                    b.costs.push(cost);
                }
            }
            8 => {
                b.row = selected as u8;
                if let (Some(user), Some((rows, ids, gun))) = (slots[actor], skills()) {
                    b.rows = rows;
                    b.icons.push(Some(7));
                    if gun {
                        b.icons.push(Some(9));
                    }
                    b.costs.resize(b.icons.len(), 0);
                    b.affinities.resize(b.icons.len(), 0);
                    b.skill_start = b.row / 6 * 6;
                    for id in ids {
                        b.icons.push(crate::inventory::skill_icon(m, id));
                        b.affinities
                            .push(crate::inventory::skill_rank(m, user, id).unwrap_or_default());
                        b.costs.push(
                            crate::inventory::skill_cost(m, user, id)
                                .unwrap_or_default()
                                .max(0) as u32,
                        );
                    }
                    // The guest updates its pending delta one logic tick
                    // after a cursor move. Use the per-row cost until the
                    // command has entered target selection.
                    b.cost = b.costs.get(selected as usize).copied().unwrap_or_default();
                    if b.party[actor]
                        .as_ref()
                        .is_some_and(|unit| unit.ailments & 0x2000 != 0)
                    {
                        // The skill check exempts scripted actions with this marker.
                        let state = m.plain_read32(0x573920)?;
                        let markers = words::<8>(m, state.checked_add(0x45a8)?)?;
                        let exempt = words::<8>(m, 0x573cb8)?;
                        b.sealed = u64::from_le_bytes(markers) & u64::from_le_bytes(exempt) == 0;
                    }
                }
            }
            10 => {
                let win = ItemWindow::read(items)?;
                b.row = win.row as u8;
                b.offset = win.start as u16;
                b.total = win.total as u16;
                for i in win.start..win.start + win.visible {
                    let (item, count) = item_at(i)?;
                    b.icons.push(item.icon);
                    b.item_counts.push(count);
                    b.rows.push(item.name);
                }
            }
            12 => {
                let g = &cmd[0x378..];
                b.row = word(g, 0x20) as u8;
                let unlocked = m.plain_read32(root.checked_add(0x2d6c)?)?;
                for (bit, label) in [
                    (14, crate::i18n::SCOUT),
                    (18, crate::i18n::FUNDRAISE),
                    (19, crate::i18n::TRADE),
                ] {
                    if unlocked & (1 << bit) != 0 {
                        b.rows.push(label.into());
                    }
                }
                if word(g, 0x1c) as usize != b.rows.len() {
                    b.rows.clear();
                }
            }
            22 | 34 | 45 => {
                if mode == 34 && word(list, 0x48) == 0 {
                    if let Some((rows, _, _)) = skills() {
                        b.skill = rows.get(selected as usize).cloned();
                    }
                }
                b.row = word(&cmd, 0x3dc + 0x48) as u8;
                b.rows = b
                    .party
                    .iter()
                    .map(|u| {
                        u.as_ref()
                            .map_or_else(|| crate::i18n::EMPTY.to_string(), |u| u.name.clone())
                    })
                    .collect();
            }
            6 | 19 => {
                // The marks belong to live slots, not species. Random-hit
                // attacks highlight every eligible opponent, just like AoE.
                let count = m.plain_read32(ptr.checked_add(0x4850)?)?;
                if (1..=12).contains(&count) {
                    for i in 0..count {
                        let e = words::<64>(m, ptr.checked_add(0x4858 + 64 * i)?)?;
                        if word(&e, 0x3c) == 1 {
                            b.enemy_targets |= 1 << i;
                        }
                        let id = half(&e, 0);
                        if mode == 19 {
                            if count == 1 {
                                b.horde = horde(m, id);
                            }
                            b.targets.push(portrait_key(m, id));
                        }
                        b.rows
                            .push(demon_name(m, id).unwrap_or_else(|| format!("#{id}")));
                    }
                }
                if b.enemy_targets == 0 {
                    b.rows.clear();
                } else {
                    b.row = b.enemy_targets.trailing_zeros() as u8;
                }
            }
            _ => {}
        }
        // Group and self confirmations have no cursor. It retains the
        // selected command and pending cost just like an enemy target.
        if matches!(mode, 18 | 19 | 35 | 36) && command == Some(Command::Flynn) {
            if let Some((name, icon, cost)) = joint() {
                b.skill = Some(name);
                b.skill_icon = icon;
                b.cost = cost;
            }
        } else if matches!(mode, 18 | 19 | 35 | 36) && command_row == 0 {
            if let (Some(user), Some((rows, ids, gun))) = (slots[actor], skills()) {
                b.skill = rows.get(selected as usize).cloned();
                b.skill_icon = match selected {
                    0 => Some(7),
                    1 if gun => Some(9),
                    n => ids.get(n as usize - 1 - usize::from(gun)).and_then(|&id| {
                        b.skill_rank =
                            crate::inventory::skill_rank(m, user, id).unwrap_or_default();
                        crate::inventory::skill_icon(m, id)
                    }),
                };
            }
            b.cost = pending_cost().unwrap_or(0);
        }
        if b.row as usize >= b.rows.len() {
            b.rows.clear();
        }
        Some(b)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn skill_anchor_leaves_one_native_step_at_either_end_of_the_window() {
        use super::skill_anchor;
        for count in 3_u8..=12 {
            let visible = u32::from(count.min(6));
            for row in 0..count {
                for dest in 0..count {
                    for start in 0..=u32::from(count) - visible {
                        if row.abs_diff(dest) < 2 {
                            assert_eq!(skill_anchor(row, count, dest, visible, start), None);
                        } else {
                            let (at, top) = skill_anchor(row, count, dest, visible, start).unwrap();
                            assert!(at < visible && top + visible <= u32::from(count));
                            assert_eq!(
                                (top + at) as i32 + if dest > row { 1 } else { -1 },
                                i32::from(dest)
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn lost_stock_is_independent_of_hp_and_knockout() {
        let mut demon = super::Unit {
            id: 1,
            hp: 230,
            ailments: 0x400,
            ..Default::default()
        };
        assert!(demon.lost());
        demon.ailments |= 2;
        assert!(demon.lost());
        demon.hp = 0;
        demon.ailments = 2;
        assert!(!demon.lost());
        demon.ailments = 0;
        assert!(!demon.lost());
    }

    #[test]
    fn empty_demon_slots_never_repeat_the_hero() {
        let slots = |a: [i16; 4]| std::array::from_fn(|i| super::party_slot(i, a[i]));
        assert_eq!(slots([-1, 1, 3, -1]), [Some(-1), Some(1), Some(3), None]);
        assert_eq!(slots([-1, -4, -4, 4]), [Some(-1), None, None, Some(4)]);
        assert_eq!(slots([-1, -1, 0, 23]), [Some(-1), None, Some(0), Some(23)]);
    }

    #[test]
    fn switching_teams_retains_the_outgoing_panel_without_commands_or_targets() {
        use super::{Battle, Unit};
        let mut party = Battle {
            mode: 23,
            partner: Some(Unit::default()),
            assist: 6,
            order: [Some(1), None, Some(0), None],
            rows: vec!["Next".into()],
            enemy_targets: 1,
            impacts: [12; 5],
            ..Default::default()
        };
        party.party[0] = Some(Unit::default());
        party.party[2] = Some(Unit {
            id: 32,
            hp: 317,
            ..Default::default()
        });
        let swap = Battle::outgoing(&party);
        assert!(swap.visible());
        assert_eq!(swap.party, party.party);
        assert_eq!(swap.partner, party.partner);
        assert_eq!(swap.assist, 6);
        assert_eq!(swap.order, party.order);
        assert_eq!(swap.party_focus(), None);
        assert!(swap.rows.is_empty() && swap.commands.is_empty());
        assert_eq!(swap.enemy_targets, 0);
        assert_eq!(swap.impacts, [0; 5]);
    }

    #[test]
    fn double_party_leader_and_items_follow_the_active_team() {
        use super::{
            party_slot,
            Command::{self, *},
            FLYNN_SLOT,
        };
        assert_eq!(party_slot(0, -2), Some(FLYNN_SLOT));
        assert_eq!(party_slot(1, -2), None);
        for actor in 0..4 {
            assert_eq!(Command::strip(actor, 3, false, true), [Skill, Item, Next]);
        }
        assert_eq!(Command::strip(2, 3, false, false), [Skill, Flee, Next]);
        assert!(Command::strip(4, 3, false, true).is_empty());
    }

    #[test]
    fn battle_callouts_use_live_lower_sprites_even_when_damage_is_absent() {
        use super::{callout, Callout, HitKind::*};
        let mut s = [0u8; 0x9c];
        let put = |bytes: &mut [u8], at: usize, v: u32| {
            bytes[at..at + 4].copy_from_slice(&v.to_le_bytes())
        };
        put(&mut s, 0, 13);
        put(&mut s, 0x20, 0.25f32.to_bits());
        put(&mut s, 0x24, 1.75f32.to_bits());
        put(&mut s, 0x98, 1);
        for (id, group, kind, x, y, slot) in [
            (u32::MAX, 15, Critical, 40f32, 109f32, 0),
            (1009, u32::MAX, Miss, 119., 111., 1),
            (1007, u32::MAX, Weak, 176., 98., 2),
            (1008, u32::MAX, Block, 277., 111., 3),
            (u32::MAX, 15, Critical, 109., 206., 4),
        ] {
            put(&mut s, 4, id);
            put(&mut s, 8, group);
            put(&mut s, 0x8c, x.to_bits());
            put(&mut s, 0x90, y.to_bits());
            assert_eq!(
                callout(&s),
                Some((
                    slot,
                    Callout {
                        kind,
                        alpha: 64,
                        scale: 175
                    }
                ))
            );
        }
        for (offset, value) in [
            (0x98, 0),
            (0x98, 256),
            (0x20, 0),
            (0x20, f32::NAN.to_bits()),
            (0x8c, 400f32.to_bits()),
            (0x90, 0),
            (4, 1006),
        ] {
            let mut copy = s;
            put(&mut copy, offset, value);
            assert_eq!(callout(&copy), None);
        }
    }

    #[test]
    fn scout_resource_depends_on_request_kind_not_on_the_number() {
        use super::{scout_resource, ScoutResource::*};
        assert_eq!(scout_resource(1, 7, 2), Some(Item(2)));
        assert_eq!(scout_resource(1, 1, 16), Some(Item(16)));
        assert_eq!(scout_resource(3, 1, 7), Some(Item(7)));
        assert_eq!(scout_resource(1, 2, 505), Some(Macca));
        assert_eq!(scout_resource(1, 3, 116), None);
        assert_eq!(scout_resource(2, 1, 13), None);
        assert_eq!(scout_resource(0, 1, 16), None);
        assert_eq!(scout_resource(1, 1, 65538), None);
    }
    #[test]
    fn horde_faces_keep_the_battle_order_and_repeated_members() {
        let mut record = [0u8; 20];
        assert!(super::horde_icons(&record).is_none());
        record[0] = 15;
        let faces = [234u16, 391, 223, 234, 391];
        for (i, face) in faces.iter().enumerate() {
            record[8 + 2 * i..10 + 2 * i].copy_from_slice(&face.to_le_bytes());
        }
        assert_eq!(super::horde_icons(&record), Some(faces));
        record[16..18].copy_from_slice(&640u16.to_le_bytes());
        assert!(super::horde_icons(&record).is_none());
    }

    #[test]
    fn outgoing_cast_keeps_the_enemy_lane_clear_until_party_feedback() {
        let mut b = super::Battle {
            mode: 19,
            actor: 3,
            enemy_targets: 15,
            ..Default::default()
        };
        let next = |mode, actor| {
            let mut cast = super::Battle {
                mode,
                actor,
                ..Default::default()
            };
            cast.party[3] = Some(super::Unit {
                hp: 75,
                ..Default::default()
            });
            cast
        };
        for mode in [28, 28, 29, 29, 29] {
            let mut cast = next(mode, 3);
            if mode == 29 {
                cast.record_effect(3, 1, -19);
                assert_eq!(cast.spent_mp, 19);
            }
            cast.follow_attack(&b);
            assert_eq!(cast.enemy_targets, 15);
            assert!(cast.rows.is_empty());
            b = cast;
        }
        let mut reflected = next(29, 3);
        reflected.record_effect(3, 0, -7);
        assert_eq!(reflected.impacts[3], -7);
        let mut blocked = next(29, 3);
        blocked.callouts[3][0] = Some(super::Callout {
            kind: super::HitKind::Block,
            alpha: 255,
            scale: 100,
        });
        let mut ally = next(29, 3);
        ally.record_effect(1, 1, 12);
        assert_eq!(ally.impacts[1], 12);
        for mut other in [
            reflected,
            blocked,
            ally,
            next(29, 4),
            next(16, 3),
            next(19, 3),
        ] {
            other.follow_attack(&b);
            assert_eq!(other.enemy_targets, 0);
        }
    }

    #[test]
    fn fixed_skill_targets_follow_the_actor_and_exclude_empty_and_fallen_slots() {
        let mut b = super::Battle {
            mode: 36,
            actor: 2,
            ..Default::default()
        };
        assert!(!b.visible());
        for (i, hp) in [(0, 595), (1, 0), (2, 522)] {
            b.party[i] = Some(super::Unit {
                hp,
                ..Default::default()
            });
        }
        assert!(b.visible() && b.rows.is_empty());
        let targets = |b: &super::Battle| std::array::from_fn(|i| b.fixed_target(i));
        assert_eq!(targets(&b), [false, false, true, false]);
        b.actor = 0;
        assert_eq!(targets(&b), [true, false, false, false]);
        b.mode = 35;
        assert_eq!(targets(&b), [true, false, true, false]);
        b.mode = 34;
        assert_eq!(targets(&b), [false; 4]);
    }

    #[test]
    fn group_confirmation_does_not_need_a_target_cursor() {
        let mut b = super::Battle {
            mode: 35,
            actor: 2,
            ..Default::default()
        };
        assert!(!b.visible());
        b.party[2] = Some(Default::default());
        assert!(b.visible());
        assert!(b.rows.is_empty());
        assert_eq!(b.party_focus(), None);
        let mut g = crate::game::Game::default();
        g.view = crate::game::View {
            page: crate::game::Page::Battle,
            mode: 35,
            ready: true,
            shortcuts: (1 << 5) | crate::actions::CONFIRM,
            ..Default::default()
        };
        let mut nav = crate::controls::Navigation::default();
        let click = crate::controls::hit_test(g.view, (215., 547.)).unwrap();
        assert!(matches!(click, crate::controls::Intent::Confirm));
        assert!(nav.command(&g, g.view, click, 20));
        let mut input = zakuro_core::services::hid::InputState::default();
        nav.apply(&g, &mut input, 20);
        assert_eq!(input.buttons, zakuro_core::services::hid::PadState::A);
    }

    #[test]
    fn healing_tracks_the_target_slot_and_leaves_the_turn_order_alone() {
        let mut b = super::Battle {
            mode: 8,
            actor: 3,
            row: 1,
            rows: vec![String::new(); 4],
            ..Default::default()
        };
        b.party[1] = Some(Default::default());
        b.party[3] = Some(Default::default());
        assert_eq!(b.party_focus(), Some(3));
        for mode in [22, 34, 45] {
            b.mode = mode;
            assert_eq!(b.party_focus(), Some(1));
            assert_eq!(b.actor, 3);
        }
        b.row = 2;
        assert_eq!(b.party_focus(), None);
        b.rows.clear();
        assert_eq!(b.party_focus(), None);
    }
    #[test]
    fn flynn_follows_next_with_or_without_fusion_lite() {
        use super::Command::{self, *};
        assert_eq!(
            Command::strip(0, 7, false, false),
            [Skill, Item, Talk, Swap, Flee, Next, Flynn]
        );
        assert_eq!(
            Command::strip(0, 8, true, false),
            [Skill, Item, Talk, Swap, Flee, Fusion, Next, Flynn]
        );
        let mut joint = [0; 0x68];
        joint[0x44] = 1;
        joint[0x64..0x66].copy_from_slice(&364u16.to_le_bytes());
        assert_eq!(super::joint_skill(&joint, Some(Flynn)), Some(364));
        assert_eq!(super::joint_skill(&joint, Some(Skill)), None);
        joint[0x44] = 0;
        assert_eq!(super::joint_skill(&joint, Some(Flynn)), None);
    }
    #[test]
    fn item_training_shares_the_hunters_strip_with_borrowed_demons() {
        use super::Command::{self, *};
        for actor in 0..=3 {
            assert_eq!(
                Command::strip(actor, 5, false, false),
                [Skill, Item, Swap, Flee, Next]
            );
        }
    }

    #[test]
    fn demon_strip_can_drop_swap_without_changing_the_last_two_commands() {
        use super::Command::{self, *};
        assert_eq!(Command::strip(3, 3, true, false), [Skill, Flee, Next]);
        assert_eq!(Command::strip(3, 4, true, false), [Skill, Swap, Flee, Next]);
        assert_eq!(
            Command::strip(0, 6, true, false),
            [Skill, Item, Talk, Swap, Flee, Next]
        );
        assert_eq!(
            Command::strip(0, 7, true, false),
            [Skill, Item, Talk, Swap, Flee, Fusion, Next]
        );
        assert!(Command::strip(4, 3, true, false).is_empty());
    }

    #[test]
    fn actor_actions_follow_battle_slots_and_optional_gun() {
        let mut slots = [0; 16];
        slots[..4].copy_from_slice(&[163, 0, 151, 0]);
        assert_eq!(
            super::command_skills(&slots, 3, false),
            Some((false, vec![163, 151]))
        );
        assert_eq!(
            super::command_skills(&slots, 4, true),
            Some((true, vec![163, 151]))
        );
        assert!(super::command_skills(&slots, 4, false).is_none());
        assert!(super::command_skills(&slots, 0, true).is_none());
    }
    #[test]
    fn scroll_keeps_shoot_and_the_last_ability() {
        let mut grid = [0; 40];
        grid[0x10] = 6;
        grid[0x1c] = 7;
        grid[0x20] = 5;
        grid[0x24] = 1;
        let (total, selected) = super::skill_cursor(&grid);
        assert_eq!((total, selected), (7, 6));
        let mut slots = [0; 16];
        for (i, id) in [10, 28, 19, 1, 81].into_iter().enumerate() {
            slots[2 * i] = id;
        }
        let (gun, ids) = super::command_skills(&slots, total, true).unwrap();
        assert!(gun);
        assert_eq!(ids[selected as usize - 2], 81);
        assert_eq!(ids[4 - 2], 19);
        assert_eq!(super::command_skills(&slots, 6, false), Some((false, ids)));
    }
    #[test]
    fn ranks_are_slot_relative_and_can_have_gaps() {
        assert_eq!(
            super::turn_order([2, 3, 0, 1]),
            [Some(2), Some(3), Some(0), Some(1)]
        );
        assert_eq!(
            super::turn_order([2, u16::MAX, 0, 1]),
            [Some(2), None, Some(0), Some(1)]
        );
        assert_eq!(super::turn_order([u16::MAX; 4]), [None; 4]);
        assert_eq!(super::turn_order([0; 4]), [None; 4]);
        assert_eq!(super::turn_order([0, 1, 2, 4]), [None; 4]);
    }
    #[test]
    fn item_confirmation_uses_absolute_row_only_for_the_active_item_command() {
        use super::{Command, ItemWindow};
        let mut grid = [0; 0x28];
        grid[0x18] = 6;
        grid[0x1c] = 27;
        grid[0x20] = 5;
        grid[0x24] = 21;
        for mode in [19, 34, 35] {
            assert_eq!(
                ItemWindow::target(&grid, mode, Some(Command::Item)),
                Some(26)
            );
            assert_eq!(ItemWindow::target(&grid, mode, Some(Command::Swap)), None);
            assert_eq!(ItemWindow::target(&grid, mode, Some(Command::Skill)), None);
        }
        assert_eq!(ItemWindow::target(&grid, 22, Some(Command::Item)), None);
        grid[0x24] += 1;
        assert!(ItemWindow::read(&grid).is_none());
        grid[0x1c] = 125;
        assert!(ItemWindow::read(&grid).is_none());
    }
    #[test]
    fn chakra_uses_the_displayed_mp_amount_even_at_the_cap() {
        let mut fx = [0; 0x158];
        let u = super::Unit {
            hp: 364,
            mp: 155,
            ..Default::default()
        };
        fx[0x124] = 17;
        fx[0x20] = 150;
        assert_eq!(super::hit_amount(&fx, 0, &u), 0);
        fx[0x4d] = 1;
        assert_eq!(super::hit_amount(&fx, 0, &u), 150);
    }
    #[test]
    fn signed_display_values_include_overkill_and_overheal() {
        assert_eq!(super::impact(44, 0, 52), -52);
        assert_eq!(super::impact(87, 125, 60), 60);
        assert_eq!(super::impact(87, 87, 60), 0);
        assert_eq!(super::impact(u16::MAX, 1, 8), 0);
    }
}
