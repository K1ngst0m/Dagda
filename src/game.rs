//! USA v2 guest state, sampled only between video ticks. No access to display planes.
use serde_json::json;
use zakuro_core::{memory::Memory, System};

pub const PROBES: &[(u32, u32)] = &[
    (0x42021c, 0),
    (0x41f020, 0),
    (0x420b70, 0),
    (0x41fe58, 0),
    (0x36b21c, 14),
    (0x48a5e4, 0),
    (0x48d98c, 0),
    (0x4900e0, 0),
    (0x217f14, 0),
    (0x202450, 0),
    (0x28cb88, 0),
    (0x379d18, 0),
    (0x20ad6c, 0),
    (0x2ccde8, 0),
    (0x227af0, 0),
    (0x26cbb8, 0),
];

/// Read only ordinary RAM. In particular, never invoke mapped device handlers for invalid pointers.
pub fn words<const N: usize>(ram: &Memory, ptr: u32) -> Option<[u8; N]> {
    const {
        assert!(N % 4 == 0, "guest word reads must span whole words");
    }
    if ptr < 0x100000 || ptr & 3 != 0 {
        return None;
    }
    let mut bytes = [0; N];
    for (i, out) in bytes.chunks_exact_mut(4).enumerate() {
        out.copy_from_slice(
            &ram.plain_read32(ptr.checked_add((i * 4) as u32)?)?
                .to_le_bytes(),
        );
    }
    Some(bytes)
}
pub fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Page {
    #[default]
    Hidden,
    Whisper,
    Stats,
    Dialogue,
    Level,
    Title,
    Offline,
    Load,
    Save,
    Field,
    Camp,
    Battle,
    Difficulty,
    List,
    Units,
    Audio,
    Name,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct View {
    pub page: Page,
    pub row: u8,
    pub count: u8,
    pub skill_start: u8,
    pub battle_info: bool,
    pub battle_settle: u8,
    pub opening_skills: bool,
    pub target_strip: bool,
    pub confirming: bool,
    pub choice: Option<u8>,
    pub speakers: bool,
    pub field_prompt: bool,
    pub partner_level: bool,
    pub partner_line: bool,
    pub horizontal_party: bool,
    pub battle_party: Option<(u8, bool)>,
    pub full_assist: bool,
    pub group_targets: u32,
    pub stock: Option<(u8, u8)>,
    pub party_marks: u32,
    pub stock_source: Option<u8>,
    pub unit_zoom: bool,
    pub swap_sheet: bool,
    pub fusion_sheet: bool,
    pub demon_data: bool,
    pub bag_sort: bool,
    pub price_visible: bool,
    pub mido_line: bool,
    pub shop_current: bool,
    pub item_scroll: bool,
    pub sorting_stock: bool,
    pub skill_change: bool,
    pub ready: bool,
    pub shortcuts: u16,
    pub mode: u8,
    pub epoch: u64,
    pub revision: u64,
}
impl View {
    fn fusion_parent(self) -> bool {
        self.page == Page::Units
            && matches!(
                self.mode,
                crate::fusion::FIRST..=crate::fusion::COMPACT_SECOND
            )
    }
    fn fusion_skills(self) -> bool {
        self.page == Page::List
            && matches!(self.mode, crate::fusion::INHERIT | crate::fusion::PARENTS)
    }
    // When the cursor jumps to the party, keep the committed summon
    // source on its original page until the player confirms or cancels.
    pub fn stock_offset(self) -> u8 {
        let row = if self.row < 4 {
            self.stock_source.unwrap_or(self.row)
        } else {
            self.row
        };
        if self.unit_zoom {
            0
        } else {
            row.saturating_sub(4) / 8 * 8
        }
    }
    pub fn battle_bar(self) -> bool {
        self.page == Page::Battle
            && (matches!(self.mode, 1 | 23) || self.opening_skills || self.short_skills())
            && self.choice.is_none()
            && !crate::actions::speaking(self)
    }
    pub fn compendium(self) -> bool {
        self.page == Page::List
            && matches!(
                self.mode,
                crate::fusion::BOOK | crate::fusion::REGISTER | crate::fusion::PREVIOUS
            )
    }
    pub fn skill_grid(self) -> bool {
        self.page == Page::Battle
            && self.mode == 8
            && self.count != 0
            && self.choice.is_none()
            && !crate::actions::speaking(self)
    }
    pub fn short_skills(self) -> bool {
        self.skill_grid() && self.count <= 3
    }
    pub fn battle_lift(self) -> i32 {
        if self.battle_info {
            78
        } else {
            i32::from(self.battle_settle)
        }
    }

    // Picking a destination restricts the cursor to the party, but the
    // stock and the selected summon source remain visible underneath.
    pub fn overview_slots(self) -> u8 {
        let stock = self.stock.map_or(0, |(_, limit)| limit);
        self.count.max(4 + stock).min(28)
    }

    // These controllers queue the answers while the question still
    // waits for a separate button press. Only the strip can take input.
    pub fn reading_question(self) -> bool {
        if self.page == Page::List && self.mode == crate::results::REPLACE && self.confirming {
            // Discarding a story skill can wait for OK before the answers exist.
            return !self.ready;
        }
        self.choice.is_some()
            && !self.ready
            && matches!(
                (self.page, self.mode),
                (Page::Stats | Page::Whisper, _)
                    | (Page::Save, 11)
                    | (Page::List, crate::status::ORDER)
                    | (
                        Page::List,
                        crate::camp::PARTNER | crate::fusion::BOOK | crate::results::REPLACE
                    )
            )
    }
    pub fn prompt_controls(self) -> bool {
        // Replacement skills and battle choices keep their own action bars.
        self.choice.is_some()
            && (matches!(
                self.page,
                Page::Hidden | Page::Stats | Page::Load | Page::Save
            ) || self.page == Page::List && self.mode != crate::results::REPLACE)
    }
}
#[derive(Default)]
pub struct Game {
    pub hold_grid: bool,
    pub title_notice: Option<u8>,
    pub dlc: crate::dlc::Panel,
    pub recipes: crate::dlc::Recipes,
    pub dds_message: bool,
    pub skill_change: Option<crate::inventory::List>,
    pub partner_offer: Option<crate::inventory::List>,
    pub file_busy: bool,
    pub name: Option<crate::name::Form>,
    pub(crate) save_ptr: u32,
    pub(crate) seen_title: u64,
    pub(crate) seen_field: u64,
    pub(crate) seen_camp: u64,
    pub view: View,
    pub slots: [Option<crate::data::Slot>; 5],
    pub(crate) slot_faces: [[Option<u16>; 3]; 5],
    pub(crate) source: [Option<[u8; 128]>; 5],
    pub map_ptr: u32,
    pub(crate) sign_until: u64,
    pub(crate) relic_until: u64,
    battle_info_until: u64,
    pub(crate) banner_until: u64,
    mido_offset: u8,
    pub command_ptr: u32,
    pub results_ptr: u32,
    seen_teach: u64,
    pub whisper: Option<crate::whisper::Whisper>,
    pub results: Option<crate::results::Summary>,
    pub stats: Option<crate::results::Allocation>,
    seen_battle: u64,
    pub battle: Option<crate::battle::Battle>,
    pub map: Option<crate::map::Map>,
    pub area: String,
    pub atlas: Option<crate::map::Atlas>,
    pub pending_atlas: crate::map::PendingAtlas,
    pub roster: Vec<Option<crate::battle::Unit>>,
    pub unit_source: Option<usize>,
    pub source_skills: Vec<(String, Option<u8>)>,
    pub fusion_parents: [u16; 2],
    pub list: Option<crate::inventory::List>,
    pub sort_stock: Option<crate::inventory::List>,
    pub help: Vec<String>,
    pub settings: Option<crate::menu::Settings>,
    pub camp: Option<crate::menu::Camp>,
    pub player: Option<crate::menu::Player>,
    pub choices: Option<crate::menu::Choice>,
}
impl Game {
    #[cfg(debug_assertions)]
    pub fn inspect(&self, mem: &Memory, dir: &std::path::Path, frame: u64) -> crate::Result<()> {
        let ptr = |x| mem.plain_read32(x).unwrap_or(0);
        for (tag, addr, size) in [
            ("help", ptr(0x57f0c8), 0x690),
            ("tmnl", ptr(0x56fd30), 0x604),
            ("terminals", 0x56fd38, 0x528),
            ("htext", ptr(ptr(0x57f0c8).wrapping_add(0x678)), 0x80),
            ("hcodes", ptr(ptr(ptr(0x57f0c8).wrapping_add(0x678))), 0x880),
            ("party", ptr(0x57f268), 0x2500),
            ("partners", ptr(0x57f260), 0x3a8),
            ("apps", ptr(0x57f238), 0x538),
            ("appdata", ptr(ptr(0x57f238).wrapping_add(0x2ac)), 0x1700),
            ("config", ptr(0x57f230), 0x4cc),
            ("sound", ptr(0x589164), 0x160),
            ("shop", ptr(ptr(0x588f98).wrapping_add(0x18)), 0x16060),
            ("shoproots", 0x588c00, 0x500),
            ("whisper", ptr(0x588c54), 0x3000),
            ("results", ptr(0x588c44), 0x8000),
            ("analyze", ptr(ptr(0x57f0a0)), 0x120),
            ("notes", ptr(0x57f244), 0x800),
            ("howto", ptr(0x57f240), 0x478),
            ("inbox", ptr(0x57f258), 0x1400),
            ("records", ptr(0x57f278), 0x2000),
            ("uiroots", 0x57f000, 0x800),
            ("movie", ptr(0x58803c), 0x7c),
            ("battle", ptr(0x573920), 0x14000),
            ("target", ptr(0x57a9a8), 0x2000),
            ("bui", ptr(0x57a9c8), 0xbfb4),
            ("command", self.command_ptr, 0x4000),
            ("battle-global", 0x57a9a8, 0x40),
            ("gstate", 0x5f15fc, 0x500),
            ("boxstate", ptr(ptr(ptr(0x57f590).wrapping_add(4))), 0x1800),
            ("dialog", ptr(0x57f58c), 0x1a28),
            ("banner", ptr(0x57f590), 0x1a28),
            ("aux", ptr(0x57f594), 0x1a28),
            ("name", ptr(0x588110), 0x590),
            ("camp", ptr(0x57f108), 0x33c0),
            ("tables", 0x5e2214, 0x680),
            ("unite", ptr(0x57f290), 0x9300),
            ("conditions", ptr(0x57f69c).wrapping_add(0x21570), 0xc0),
            ("sort", ptr(0x57f280), 0x878),
            ("bible", ptr(0x57f0bc), 0x10000),
            ("status", ptr(0x588fe8), 0x3000),
            ("quest", ptr(0x57f28c), 0x2100),
            ("navi", self.map_ptr, 0x20648),
            ("navowner", ptr(0x587f28), 0x100),
            ("worldpos", ptr(0x581288), 0x120),
            ("save", self.save_ptr, 0x724),
            ("play", ptr(0x57f69c), 0x5900),
        ] {
            if addr < 0x100000 || addr > 0x40000000 {
                continue;
            }
            let mut buf = Vec::with_capacity(size);
            for i in (0..size).step_by(4) {
                if let Some(raw) = mem.plain_read32(addr + i as u32) {
                    buf.extend_from_slice(&raw.to_le_bytes())
                } else {
                    break;
                }
            }
            if !buf.is_empty() {
                std::fs::write(dir.join(format!("{tag}-{frame}.bin")), buf)?
            }
        }
        Ok(())
    }
    pub fn update(
        &mut self,
        sys: &mut System,
        frame: u64,
        mut trace: Option<&mut dyn std::io::Write>,
    ) -> crate::Result<()> {
        let hits = sys.recompiled.as_mut().unwrap().take_observations();
        let saw = |index: usize| hits[index] != u32::MAX;
        if saw(15) {
            self.results_ptr = hits[15];
            self.seen_teach = frame;
        }
        if saw(10) {
            self.seen_battle = frame;
            self.command_ptr = hits[10];
        }
        if saw(12) {
            self.command_ptr = hits[12];
        }
        if saw(4) {
            self.seen_title = frame
        }
        if saw(5) {
            self.seen_field = frame;
            self.map_ptr = hits[5]
        }
        if saw(9) {
            self.seen_camp = frame
        }
        if saw(3) || (saw(0) && hits[0] != self.save_ptr) {
            self.save_ptr = if saw(0) { hits[0] } else { hits[3] };
            self.view.epoch += 1;
            self.slots = Default::default();
            self.source = Default::default();
        }
        if saw(0) {
            self.save_ptr = hits[0]
        }
        if saw(2) && hits[2] == self.save_ptr {
            self.save_ptr = 0
        }
        let mem = &sys.memory;
        let save = words::<0x44c>(mem, self.save_ptr);
        let title_ptr = mem.plain_read32(0x589170).unwrap_or_default();
        let title = words::<0x94>(mem, title_ptr);
        let old = self.view;
        let mut next = View {
            epoch: old.epoch,
            revision: old.revision,
            count: 5,
            ..View::default()
        };
        let mut changed = false;
        let recent = |stamp: u64| stamp > 0 && frame - stamp <= 3;
        // File operations outlive individual panels. During confirmation
        // or a completion prompt the active view can be Dialogue.
        let file = save
            .as_ref()
            .filter(|b| b[4] == 0 && b[7] <= 22 && word(*b, 0x2f8) < 5);
        self.file_busy = file.is_some_and(|b| b[7] != 4);
        if let Some(data) = file {
            next.page = if data[5] == 0 { Page::Load } else { Page::Save };
            next.row = word(data, 0x2f8) as u8;
            next.mode = data[7];
            next.ready =
                data[7] == 4 && data[0x12] == 0 && data[0x30c] == 0 && word(data, 0x448) == 5;
            for i in 0..5 {
                let start = 0x6c + i * 128;
                let raw =
                    (data[0x2ec + i] != 0).then(|| data[start..start + 128].try_into().unwrap());
                if self.source[i] != raw {
                    self.slots[i] = raw
                        .as_ref()
                        .map(|bytes: &[u8; 128]| crate::data::Slot::read(mem, bytes));
                    // The preview header describes that slot, even while another
                    // party is live and the overwrite prompt owns the cursor.
                    self.slot_faces[i] = std::array::from_fn(|j| {
                        let id = crate::data::half(raw.as_ref()?, 0x5c + j * 2);
                        (id != 0)
                            .then(|| crate::battle::portrait_key(mem, id))
                            .flatten()
                    });
                    self.source[i] = raw;
                    changed = true;
                }
            }
        } else if let Some(ref data) = title.filter(|b| {
            // New Game retains its cursor while difficulty and opening text own the screen.
            // Load and the other rows use the same flag during their own transitions.
            let row = word(b, 8);
            recent(self.seen_title) && row < 5 && b[0x10] == 0 && (row != 0 || b[0x3d] == 0)
        }) {
            next.page = Page::Title;
            next.row = word(data, 8) as u8;
            next.ready = data[0x60] != 0;
        } else if recent(self.seen_battle)
            && self.seen_battle >= self.seen_camp
            && self.seen_battle >= self.seen_field
        {
            next.page = Page::Battle;
            if saw(10) || saw(12) {
                let mut battle =
                    crate::battle::Battle::read(mem, self.command_ptr, self.battle.as_ref());
                if let (Some(prev), Some(b)) = (&self.battle, &mut battle) {
                    b.follow_attack(prev);
                    // Preserve the outgoing tiles for drawing only. The guest
                    // has already retired their cursor and click targets.
                    if b.mode == 9
                        && prev.actor == b.actor
                        && (prev.mode == 1 || old.opening_skills)
                    {
                        b.commands = prev.commands;
                        b.command_row = prev.command_row;
                    }
                }
                changed |= self.battle != battle;
                if self.battle.as_ref().map(|b| (b.actor, b.offset))
                    != battle.as_ref().map(|b| (b.actor, b.offset))
                {
                    next.epoch += 1;
                }
                self.battle = battle;
            }
            if let Some(b) = &self.battle {
                next.row = b.row;
                next.skill_start = b.skill_start;
                next.partner_line = b.partner_line;
                next.battle_party =
                    Some((b.party.iter().flatten().count() as u8, b.partner.is_some()));
                next.horizontal_party = matches!(b.mode, 19 | 28 | 29) && b.enemy_targets != 0;
                next.full_assist = b.mode == 32 && b.assist == 8;
                next.count = b.rows.len() as u8;
                next.item_scroll = b.mode == 10 && usize::from(b.total) > b.rows.len();
                next.mode = b.mode;
                next.ready = b.visible() && !b.rows.is_empty();
            }
        } else if recent(self.seen_camp) && self.seen_camp >= self.seen_field {
            next.page = Page::Camp;
        } else if recent(self.seen_field) {
            next.page = Page::Field;
        }
        if matches!(next.page, Page::Field | Page::Camp) {
            let player = crate::menu::player(mem);
            changed |= self.player != player;
            self.player = player;
        }
        // The sign can still be on screen for several vblanks after its
        // last draw. Hold through scanout and brief camera movement.
        if crate::projection::take_field_sign() && next.page == Page::Field {
            self.sign_until = frame + 24;
        }
        if next.page == Page::Field && saw(5) {
            let map = crate::map::Map::read(mem, self.map_ptr);
            if let Some(info) = &map {
                if self.map.as_ref().is_none_or(|last| {
                    last.id != info.id
                        || last.section != info.section
                        || last.caption != info.caption
                        || last.goal != info.goal
                        || last.world.as_ref().map(|w| &w.area)
                            != info.world.as_ref().map(|w| &w.area)
                        || last.floor != info.floor
                        || last.rooms != info.rooms
                }) {
                    self.area = info.name(mem);
                    if info.world.is_none() && self.atlas.as_ref().is_none_or(|a| a.id != info.id) {
                        self.atlas = self.pending_atlas.take(info.id).or_else(|| {
                            sys.title
                                .as_ref()
                                .and_then(|t| crate::map::Atlas::load(t, info.id))
                        });
                    }
                }
            }
            changed |= map != self.map;
            self.map = map;
        }
        if next.page == Page::Battle && next.mode == 6 {
            let tab = crate::battle::analysis_tab(mem);
            self.install_list(tab, &mut next, &mut changed);
        }
        let mut camp_party = false;
        let mut sorting_units = false;
        if next.page == Page::Camp {
            let camp = crate::menu::camp(mem);
            camp_party = camp.as_ref().is_some_and(crate::menu::Camp::party_sheet);
            if saw(9) {
                let roster = crate::menu::roster(mem);
                changed |= roster != self.roster;
                self.roster = roster;
            }
            if let Some(info) = &camp {
                next.mode = info.group;
                next.row = info.row;
                next.count = info.entries.len() as u8;
                next.ready = info.open;
            }
            let list = crate::inventory::sort_menu(mem).or_else(|| {
                camp.as_ref()
                    .and_then(|c| crate::inventory::list(mem, c, &self.recipes))
            });
            // The same sorting dialog is shared by several camp pages.
            // Keep the underlying artwork in the owner's coordinate system.
            // L/R can leave the list unavailable for 18 ticks, while
            // the upper status sheet is still drawn by the same task.
            next.demon_data = camp.as_ref().is_some_and(|c| c.group == 7 && c.state == 36);
            if let (Some(owner), Some(l)) = (&camp, &list) {
                sorting_units =
                    l.mode == 106 && matches!(owner.group, 4 | 8 | 10) && old.swap_sheet;
                next.bag_sort = l.mode == 106 && matches!(owner.group, 3 | 9);
            }
            self.install_list(list, &mut next, &mut changed);
            if next.page == Page::List && next.mode == crate::journal::MODE {
                next.shortcuts = crate::journal::shortcuts(mem).unwrap_or_default();
            }
            if next.page == Page::Camp {
                let selection = camp.as_ref().and_then(|c| c.fusion.as_ref());
                let field = matches!(next.mode, 2 | 3)
                    .then(|| crate::menu::field_panel(mem))
                    .flatten();
                if let Some(panel) = field {
                    next.page = Page::Units;
                    next.count = panel.count;
                    next.row = panel.row;
                    next.ready = panel.ready;
                    if panel.group {
                        next.group_targets = crate::menu::group_slots(&self.roster);
                    }
                    next.unit_zoom = panel.zoom || panel.group && panel.count > 12;
                } else if selection.is_some_and(|s| s.message) {
                    // The failed attempt leaves the rows drawn underneath,
                    // but Mido now owns input, including auto and next.
                    next.page = Page::Hidden;
                } else if let Some((row, count, zoom)) = crate::menu::panel_cursor(mem) {
                    if let Some(s) = selection {
                        next.mode = s.mode();
                    } else {
                        next.unit_zoom = zoom;
                    }
                    next.page = Page::Units;
                    next.row = row;
                    next.count = count;
                    next.ready = true;
                }
            }
            changed |= self.camp != camp;
            self.camp = camp;
        }
        if next.page == Page::Hidden {
            let list = crate::inventory::terminal(mem)
                .or_else(|| crate::inventory::teleporter(mem))
                .or_else(|| crate::inventory::mikado(mem))
                .or_else(|| crate::results::replacement(mem))
                .or_else(|| crate::shop::read(mem));
            self.install_list(list, &mut next, &mut changed);
        }
        // The Cathedral still reports its parent command while the roster
        // hands input to a profile, a fusion result or a different tab.
        if next.page == Page::Camp
            && next.mode == 10
            && !next.ready
            && self.camp.as_ref().is_some_and(|c| c.state == 32)
        {
            next.page = Page::Hidden;
        }
        let mut parents = [0; 2];
        if matches!(next.page, Page::Hidden | Page::Battle) {
            if let Some(list) = crate::fusion::combat::preview(mem) {
                self.install_list(Some(list), &mut next, &mut changed);
            } else if let Some((row, count, zoom)) = crate::menu::panel_cursor(mem) {
                let roster = crate::menu::roster(mem);
                changed |= roster != self.roster;
                self.roster = roster;
                next.page = Page::Units;
                next.row = row;
                next.count = count;
                next.ready = true;
                // The same stock panel opens for a revive, an item, a
                // summon and a swap. The command survives while that
                // panel owns input, including after its opening animation.
                next.mode = match self.battle.as_ref().map(|b| b.mode) {
                    Some(20) => 2,
                    Some(21) => 3,
                    Some(7) => 4,
                    _ => {
                        if let Some((mode, ids)) = crate::fusion::combat::picker(mem) {
                            parents = ids;
                            mode
                        } else {
                            26
                        }
                    }
                };
                next.unit_zoom = zoom;
            }
        }
        changed |= self.fusion_parents != parents;
        self.fusion_parents = parents;
        // The swap sheet stays underneath L/R tabs and the short
        // input handoff between selecting a demon and seeing its art.
        if next.page == Page::Camp && camp_party {
            // No grid while the controller hands off to a shoulder-button tab.
            next.page = Page::Hidden;
            next.ready = false;
        }
        let materials = next.fusion_parent();
        next.swap_sheet = sorting_units
            || match next.page {
                Page::List => {
                    matches!(
                        next.mode,
                        2 | crate::fusion::INHERIT | crate::fusion::PARENTS
                    ) || camp_party
                        && matches!(
                            next.mode,
                            crate::status::HERO
                                | crate::status::DEMON
                                | crate::status::ORDER
                                | crate::status::EQUIPMENT
                                | crate::database::PROFILE
                        )
                }
                Page::Units => materials || matches!(next.mode, 2 | 4 | 8 | 26),
                Page::Battle => next.mode == 26,
                Page::Hidden => old.swap_sheet || camp_party,
                _ => false,
            };
        // Remember which layout owns the status sheet before L/R routes
        // the input to a generic skill or biography tab below.
        next.fusion_sheet = materials || next.fusion_skills();
        crate::projection::swap_sheet(next.swap_sheet);
        if next.page != Page::Hidden {
            crate::projection::fusion_materials(materials);
        }
        let partners = if crate::controls::camp_sidebar(next)
            || next.bag_sort
            || next.page == Page::List && next.mode == crate::database::LOG
            || next.page == Page::List && matches!(next.mode, 3 | crate::camp::APP)
        {
            mem.plain_read32(0x57f260)
                .and_then(|p| mem.plain_read32(p.checked_add(0x324)?))
                .filter(|n| (1..=12).contains(n))
                .unwrap_or(5)
        } else {
            0
        };
        crate::projection::camp_view(
            partners,
            next.page == Page::List && next.mode == crate::database::LOG,
        );
        // L/R temporarily routes input to Status without closing the unit grid.
        if next.page == Page::Units
            && mem
                .plain_read32(0x57f268)
                .and_then(|p| p.checked_add(0x40))
                .and_then(|p| mem.plain_read32(p))
                .is_some_and(|bits| bits >> 24 == 1)
        {
            if let Some(mut list) = crate::status::party(mem) {
                list.mode = match list.mode {
                    crate::status::HERO => crate::status::VIEW_HERO,
                    crate::status::DEMON => crate::database::SKILLS,
                    mode => mode,
                };
                self.install_list(Some(list), &mut next, &mut changed);
                next.group_targets = 0;
                next.unit_zoom = false;
            } else {
                // The inactive grid still publishes its last cursor until the
                // requested tab is ready. It owns neither drawing nor input.
                next.page = Page::Hidden;
                next.ready = false;
            }
        }
        // The original controller goes silent for a few frames even between
        // adjacent detail tabs. Keep the portrait still during this gap.
        if next.swap_sheet && next.page != Page::Hidden {
            crate::projection::party_detail(materials || next.page == Page::List);
            crate::projection::inheritance(next.fusion_skills());
        }
        if next.swap_sheet
            && next.page == Page::Hidden
            && next.mode == 10
            && crate::fusion::leaving_picker(mem)
        {
            crate::projection::party_detail(true);
            crate::projection::inheritance(true);
        }
        let source = if next.page == Page::Units && matches!(next.mode, 2 | 4 | 26) {
            crate::menu::source_slot(mem, next.mode).filter(|&i| {
                self.roster.get(i).is_some_and(|slot| {
                    slot.is_some() || (matches!(next.mode, 4 | 26) && (1..4).contains(&i))
                })
            })
        } else {
            None
        };
        changed |= self.unit_source != source;
        self.unit_source = source;
        // Empty destinations have no stats of their own. Keep the confirmed
        // source separate from the destination cursor and its action mask.
        if let Some(unit) = source
            .filter(|&i| {
                next.swap_sheet
                    && i >= 4
                    && self
                        .roster
                        .get(next.row as usize)
                        .is_some_and(Option::is_none)
            })
            .and_then(|i| self.roster.get(i)?.as_ref())
        {
            if changed || self.source_skills.is_empty() {
                self.source_skills = unit
                    .skills
                    .iter()
                    .map(|&id| {
                        (
                            crate::battle::skill_name(mem, id),
                            crate::inventory::skill_icon(mem, id),
                        )
                    })
                    .collect();
            }
        } else {
            self.source_skills.clear();
        }
        let marks = crate::projection::take_party_marks();
        if next.swap_sheet && next.page == Page::Units {
            next.stock_source = source.filter(|&slot| slot >= 4).map(|slot| slot as u8);
            if next.mode == 4 {
                next.party_marks = marks.unwrap_or_else(|| {
                    if old.unit_zoom == next.unit_zoom && old.stock_offset() == next.stock_offset()
                    {
                        old.party_marks
                    } else {
                        0
                    }
                });
            }
        }
        next.shop_current =
            next.page == Page::List && crate::shop::fitting(next.mode) && crate::shop::current(mem);
        if next.page == Page::List && crate::shop::browsing(next.mode) {
            next.shortcuts = crate::actions::shop_actions(mem).unwrap_or_default();
            // The list stays on screen while the shopkeeper waits for Next.
            // Stop a pending pointer selection from reaching the next customer action.
            if (next.shortcuts ^ old.shortcuts) & crate::actions::NEXT != 0 {
                next.epoch += 1;
            }
            if next.shortcuts & crate::actions::NEXT != 0 {
                next.ready = true;
                next.count = 0;
            }
        } else if next.page == Page::List && next.mode == crate::inventory::MIKADO {
            next.shortcuts = crate::actions::read(mem).unwrap_or_default();
            next.ready = next.shortcuts & crate::actions::CONFIRM != 0;
        } else if next.page == Page::List && crate::inventory::gear_page(next.mode) {
            next.shortcuts = crate::actions::gear_actions(mem).unwrap_or_default();
        } else if next.page == Page::Camp
            || (next.page == Page::List
                && matches!(
                    next.mode,
                    2 | 3 | crate::camp::APP | crate::results::REPLACE
                ))
        {
            next.shortcuts = crate::actions::read(mem).unwrap_or_default();
        }
        if matches!(next.page, Page::Units | Page::Battle) {
            if next.mode < crate::fusion::FIRST {
                let mask = crate::actions::read(mem).unwrap_or_default();
                // The skill's action strip survives closing the list. The
                // target controller is still empty during this handoff.
                next.shortcuts = if next.page == Page::Battle
                    && next.mode == 18
                    && self.battle.as_ref().is_some_and(|b| b.skill.is_some())
                {
                    0
                } else {
                    crate::actions::combat_shortcuts(next, mask)
                };
                if next.page == Page::Battle
                    && next.shortcuts != 0
                    && self.battle.as_ref().is_some_and(|b| b.visible())
                {
                    next.ready = true;
                }
            }
            // Mode 9 separates the command strip from the first live skill row.
            // Keep the strip only if this actor already had a command strip. New
            // turns also pass through mode 9, with no previous menu to preserve.
            next.opening_skills = next.page == Page::Battle
                && next.mode == 9
                && self.battle.as_ref().is_some_and(|b| !b.commands.is_empty())
                && next.epoch == old.epoch
                && (old.opening_skills || old.mode == 1 && old.battle_bar())
                && crate::actions::transitioning(next);
            if !next.opening_skills {
                let help = crate::menu::help(mem);
                changed |= self.help != help;
                self.help = help;
            }
        }
        if crate::actions::party_confirm(
            next,
            source,
            self.roster
                .get(next.row as usize)
                .is_some_and(Option::is_none),
        ) {
            next.shortcuts |= crate::actions::CONFIRM;
        }
        let whisper = if recent(self.seen_teach) {
            crate::whisper::Whisper::read(mem, self.results_ptr)
        } else if next.page == Page::Hidden {
            mem.plain_read32(crate::results::ROOT)
                .filter(|&p| {
                    p >= 0x100000
                        && p < 0x40000000
                        && mem.plain_read32(p + 0x4364) == Some(18)
                        && mem.plain_read32(p + 0x436c) == Some(10)
                })
                .and_then(|p| crate::whisper::Whisper::read(mem, p))
        } else {
            None
        };
        if let Some(w) = &whisper {
            next.page = Page::Whisper;
            next.shortcuts = crate::actions::read(mem).unwrap_or_default();
            next.ready = matches!(w.mode, 3 | 4);
            next.mode = w.mode;
            next.row = w.row;
            next.count = w.slots[usize::from(w.mode != 4)].len() as u8;
        }
        changed |= self.whisper != whisper;
        self.whisper = whisper;
        let settings = crate::menu::settings(mem);
        if let Some(c) = &settings {
            next.page = if c.levels.is_some() {
                Page::Audio
            } else {
                Page::Difficulty
            };
            next.count = c.labels.len() as u8;
            next.row = c.row;
            next.ready = c.ready;
        }
        changed |= self.settings != settings;
        self.settings = settings;
        if next.page == Page::Field && self.map.as_ref().is_some_and(|v| v.open) {
            next.mode = 1;
        }
        let name = crate::name::Form::read(mem);
        if let Some(n) = &name {
            next.page = Page::Name;
            next.row = n.row;
            next.mode = n.phase;
            next.ready = n.phase == 2;
            next.count = 94;
        }
        changed |= self.name != name;
        self.name = name;
        let stats = crate::results::Allocation::read(mem);
        if let Some(s) = &stats {
            next.page = Page::Stats;
            next.count = 5;
            next.row = s.row;
            next.ready = s.ready;
        }
        changed |= stats != self.stats;
        self.stats = stats;
        // Medusa stages her replies while Next still belongs to the current
        // line. Publishing them now would disable the Next button itself.
        let battle_line = next.page == Page::Battle && next.shortcuts & crate::actions::NEXT != 0;
        // The Hunter App controller queues Purchase/Cancel while the old Sort/Back
        // strip is still visible. Wait for the question's own action strip.
        let app_list = next.page == Page::List
            && next.mode == crate::camp::APP
            && crate::actions::enabled(next, zakuro_core::services::hid::PadState::X);
        let mut choices =
            crate::menu::choices(mem).filter(|c| c.interactive || !(battle_line || app_list));
        // Party > Talk and DDS keep Camp alive while the message
        // window owns input. A gift can lead straight into another
        // conversation or a skill change, without reopening the menu.
        let command = self
            .camp
            .as_ref()
            .filter(|_| next.page == Page::Camp)
            .and_then(|c| Some((c.group, c.state, c.entries.get(c.row as usize)?.id)));
        // Cathedral notices, Mido's introduction and missing components
        // all keep the command/list controller alive behind the message.
        let cathedral_actions = match next.page {
            Page::Camp if matches!(next.mode, 8 | 10 | 11) => next.shortcuts,
            Page::List if matches!(next.mode, crate::fusion::QUESTIONS|102..=105 | crate::fusion::INHERIT | 108..=110 | crate::fusion::RECIPE | crate::fusion::COMPACT) => {
                crate::actions::read(mem).unwrap_or_default()
            }
            _ => 0,
        };
        let cathedral_line = cathedral_actions & crate::actions::NEXT != 0;
        let dds = command == Some((9, 70, 51));
        let talk = command == Some((4, 74, 17));
        if talk {
            next.page = Page::Hidden;
            next.mode = 0;
        }
        let change = (talk
            && crate::actions::enabled(next, zakuro_core::services::hid::PadState::A))
        .then(|| crate::status::skill_change(mem))
        .flatten();
        next.skill_change = change.is_some();
        changed |= self.skill_change != change;
        self.skill_change = change;
        let difficulty_message = next.page == Page::Difficulty && !next.ready;
        // The completion message can wait indefinitely for Next. Don't
        // leave a disabled slot selector on top of its action bar.
        let file_message = matches!(next.page, Page::Load | Page::Save) && !next.ready;
        // The field controller survives full-page announcements and
        // conversations with overworld NPCs. A hidden map cannot take clicks.
        let field_map = self
            .map
            .as_ref()
            .filter(|map| next.page == Page::Field && !map.open && map.scanning.is_none());
        let field_message = field_map.is_some_and(|map| map.keys == crate::map::FieldKeys::Off);
        if (matches!(next.page, Page::Hidden | Page::Battle)
            || field_message
            || difficulty_message
            || file_message
            || cathedral_line
            || dds)
            && !choices.as_ref().is_some_and(|choice| choice.interactive)
        {
            if let Some(mask) = crate::dialogue::read(mem)
                // Between successive fusion notices the message task leaves
                // its steady state. Its live Next strip still owns input.
                .or_else(|| crate::actions::cathedral_message(cathedral_actions))
                .or_else(|| {
                    if !file_message {
                        return None;
                    }
                    crate::dialogue::storage_notice(next, crate::actions::read(mem)?)
                })
                .filter(|&mask| next.page != Page::Battle || mask == crate::dialogue::TUTORIAL)
            {
                // The script can stage the answers before the player
                // advances the line. Keep Next clickable until the guest
                // changes the action bar or activates the choice cursor.
                choices = None;
                next.mode = if next.page == Page::Battle {
                    crate::dialogue::BATTLE_TUTORIAL
                } else {
                    mask
                };
                next.field_prompt = field_message;
                next.page = Page::Dialogue;
                next.price_visible = matches!(mask, 13..=15) && crate::dialogue::price_visible(mem);
                next.row = 0;
                next.ready = true;
                next.count = crate::dialogue::actions(mask).count() as u8;
            }
        }
        if let Some(dialog) = &choices {
            // Elevators and world interactions keep the map task alive.
            // Keep the floor and travel direction visible but retire the
            // field input epoch. A cached map from an earlier room is stale.
            if next.page == Page::Field {
                next.field_prompt = field_map.is_some() && dialog.speech.is_none();
                next.page = Page::Hidden;
                next.mode = 0;
            }
            next.ready = dialog.interactive;
            next.count = dialog.lines.len() as u8;
            next.choice = Some(dialog.row);
            next.speakers = dialog.speech.is_some();
            if next.prompt_controls() {
                next.shortcuts = crate::actions::prompt(mem, next).unwrap_or_default();
            }
            if next.page == Page::Hidden {
                let help = if self.skill_change.is_some() {
                    vec![]
                } else {
                    crate::menu::choice_help(mem)
                };
                changed |= help != self.help;
                self.help = help;
            }
        }
        // The new partner shows their skills while speaking, before the
        // prompt to change partners takes ownership of the controls.
        let introduction = next.page == Page::Dialogue
            && next.choice.is_none()
            && next.mode < crate::dialogue::TUTORIAL;
        let recruiting = next.page == Page::Hidden && next.choice.is_some() && next.count == 2;
        let offer = ((introduction || recruiting)
            && !next.speakers
            && !next.field_prompt
            && !next.skill_change)
            .then(|| crate::database::partner_offer(mem, introduction))
            .flatten();
        changed |= self.partner_offer != offer;
        self.partner_offer = offer;
        changed |= self.dds_message != dds;
        self.dds_message = dds;
        if dds {
            crate::projection::camp_view(0, false);
        }
        let results = (next.page == Page::Dialogue
            && !dds
            && !talk
            && !cathedral_line
            && !field_message
            && !difficulty_message
            && !file_message
            && next.mode < crate::dialogue::TUTORIAL)
            .then(|| crate::results::Summary::read(mem))
            .flatten();
        if let Some(crate::results::Summary::Level { slot, list, .. }) = &results {
            if !matches!(&self.results,Some(crate::results::Summary::Level{slot:prev,..}) if slot==prev)
            {
                next.epoch += 1;
            }
            next.page = Page::Level;
            next.count = list.entries.len() as u8;
            next.row = list.row;
            next.partner_level = *slot >= 25;
        }
        changed |= results != self.results;
        crate::projection::result_cards(crate::results::card_slide(mem));
        self.results = results;
        if let Some(row) = self.title_notice {
            if next.page == Page::Title && next.choice.is_none() && next.row == row {
                next.page = Page::Offline;
                next.count = 1;
                if row == 3 {
                    self.dlc.detected = crate::dlc::downloaded(mem).unwrap_or(0);
                    next.confirming = self.dlc.confirming;
                    next.count = self.dlc.buttons();
                }
                next.mode = row;
                next.row = 0;
            } else {
                self.title_notice = None;
            }
        }
        if matches!(next.page, Page::Camp | Page::Units) {
            next.stock = crate::menu::stock(mem);
        }
        // The Info strip remains in the scanout queue for several ticks
        // after the last draw. Freeze the same offset for drawing and clicks.
        if crate::projection::take_battle_info() && next.page == Page::Battle {
            self.battle_info_until = frame + 4;
        }
        // The partner timer also runs in encounters without a visible
        // banner. Lift only for a real draw. Ease both sides back together
        // once the last queued banner has left the screen.
        if next.battle_bar() || next.skill_grid() {
            next.battle_info = self.battle_info_until >= frame;
            if !next.battle_info && self.battle_info_until > 0 {
                let elapsed = frame - self.battle_info_until;
                if elapsed < 10 {
                    let t = elapsed as f32 / 10.;
                    next.battle_settle = (78. * (1. - t * t * (3. - 2. * t))).round() as u8;
                }
            }
        }
        next.target_strip = next.page == Page::Battle
            && next.mode == 19
            && next.choice.is_none()
            && !crate::actions::speaking(next)
            && self.battle.as_ref().is_some_and(|b| {
                b.item.is_none()
                    && b.skill.is_some()
                    && !b.rows.is_empty()
                    && b.party.get(b.actor as usize).is_some_and(Option::is_some)
            });
        crate::projection::targeting(
            next.target_strip || (next.page == Page::Battle && next.mode == 18),
        );
        if next.page == Page::Battle && next.mode == 19 {
            if let Some(b) = self
                .battle
                .as_ref()
                .filter(|b| b.enemy_targets.count_ones() > 1)
            {
                next.group_targets = u32::from(b.enemy_targets);
            }
        }
        next.mido_line = cathedral_line
            && next.page == Page::Dialogue
            && self
                .camp
                .as_ref()
                .is_some_and(|c| matches!(c.group, 8 | 10 | 11));
        let modal_changed =
            self.choices.as_ref().map(|c| &c.lines) != choices.as_ref().map(|c| &c.lines);
        changed |= self.choices != choices;
        self.choices = choices;
        if old.page != next.page
            || old.reading_question() != next.reading_question()
            || old.shop_current != next.shop_current
            || old.mido_line != next.mido_line
            || (old.group_targets != 0) != (next.group_targets != 0)
            || old.speakers != next.speakers
            || modal_changed
            || (matches!(
                next.page,
                Page::Camp
                    | Page::Units
                    | Page::Battle
                    | Page::List
                    | Page::Whisper
                    | Page::Level
                    | Page::Dialogue
            ) && old.mode != next.mode)
        {
            next.epoch += 1
        }
        if changed || old != next {
            next.revision += 1
        }
        // Move Mido while the notices own the screen. Waiting for the
        // command grid makes its first few frames clip his glasses.
        crate::projection::cathedral_dialogue(next.mido_line);
        let search = crate::controls::cathedral(next)
            || next.mido_line
            || (next.page == Page::List
                && matches!(
                    next.mode,
                    crate::fusion::COMPACT | crate::fusion::SEARCH | crate::fusion::QUESTIONS
                ));
        let partner_tab =
            next.page == Page::Camp && self.camp.as_ref().is_some_and(|c| c.state == 72);
        crate::projection::partners(
            partner_tab
                || next.page == Page::List
                    && matches!(
                        next.mode,
                        crate::camp::PARTNER | crate::database::PARTNER_SKILLS
                    ),
        );
        crate::projection::journal(next.page == Page::List && next.mode == crate::journal::MODE);
        crate::projection::compendium(next);
        self.mido_offset = if search {
            (self.mido_offset + 1).min(14)
        } else {
            self.mido_offset.saturating_sub(1)
        };
        let s = f32::from(self.mido_offset) / 14.;
        let walking = next.page == Page::Field && self.map.as_ref().is_some_and(|m| m.free_look());
        crate::projection::mapper(next);
        let world = next.page == Page::Field
            && self
                .map
                .as_ref()
                .is_some_and(|m| m.world.is_some() && !m.open);
        let (relic, banner) = crate::projection::sync_hud(world, s * s * (3. - 2. * s));
        if walking && relic {
            self.relic_until = frame + 6;
        }
        if walking && banner {
            self.banner_until = frame + 5;
        }
        self.view = next;
        if let Some(out) = trace.as_mut() {
            let samples = PROBES
                .iter()
                .enumerate()
                .filter(|(i, _)| saw(*i))
                .map(|(i, (pc, _))| (format!("{pc:x}"), format!("{:x}", hits[i])))
                .collect::<std::collections::BTreeMap<_, _>>();
            writeln!(
                out,
                "{}",
                json!({"f":frame,"dlc":crate::dlc::downloaded(mem),"skill_change":changed.then_some(&self.skill_change),"partner_offer":changed.then_some(&self.partner_offer),"whisper":changed.then_some(&self.whisper),"stats":changed.then_some(&self.stats),"results":changed.then_some(&self.results),"name":(changed&&next.page==Page::Name).then_some(&self.name),"samples":samples,"view":self.view,"map":(next.page==Page::Field&&changed).then_some(&self.map),"location":self.area,"prompt":self.choices,"unit_source":self.unit_source,"list":(changed&&next.page==Page::List).then_some(&self.list),"help":(changed&&matches!(next.page,Page::Units|Page::Battle)).then_some(&self.help),"settings":(old!=next).then_some(&self.settings),"roster":(changed&&next.page==Page::Camp).then_some(&self.roster),"battle":(next.page==Page::Battle && changed).then_some(&self.battle),"player":(old!=next).then_some(&self.player),"camp":(old!=next&&next.page==Page::Camp).then_some(&self.camp),"slots":(old!=next&&save.is_some()).then_some(&self.slots),"between":sys.shows_between(),"file_busy":self.file_busy,"flags":save.map(|x|x[..24].to_vec()),
                   "title_bytes":title.map(|x|x[0x60..0x78].to_vec()),
                   "title":title.map(|x|json!([format!("{title_ptr:08x}"),word(&x,8),x[0x10],x[0x60],x[0x61],x[0x62],f32::from_bits(word(&x,0x6c))])),
                   "save":save.map(|x|json!([format!("{:08x}",self.save_ptr),x[4],x[7],x[8],x[0x12],x[0x14],x[0x15],x[0x5c],x[0x68],&x[0x2ec..0x2f1],word(&x,0x2f4),word(&x,0x2f8),x[0x30c],word(&x,0x448)])),
                   "headers":save.filter(|_|saw(1)).map(|x|x[0x6c..0x2ec].chunks_exact(128).map(|s|s.iter().map(|v|format!("{v:02x}")).collect::<String>()).collect::<Vec<_>>())
                })
            )?;
        }
        Ok(())
    }
}

impl Game {
    fn install_list(
        &mut self,
        list: Option<crate::inventory::List>,
        next: &mut View,
        changed: &mut bool,
    ) {
        if let Some(l) = &list {
            next.page = Page::List;
            next.mode = l.mode;
            next.count = l.entries.len() as u8;
            if l.mode == crate::database::INBOX {
                next.item_scroll = l.total > u16::from(next.count);
            }
            next.ready = l.ready;
            next.confirming = l.confirming;
            if next.confirming != self.view.confirming {
                next.epoch += 1;
            }
            next.row = l.row;
            if self.list.as_ref().map(|v| (v.start, &v.heading)) != Some((l.start, &l.heading)) {
                next.epoch += 1;
            }
        }
        // Mode 106 is shared with equipment sorting. Keep only the stock
        // from an immediately preceding buy/sell page, never its input map.
        if next.mode == 106 && next.page == Page::List {
            if !self.view.sorting_stock {
                self.sort_stock = self
                    .list
                    .take()
                    .filter(|prev| self.view.page == Page::List && crate::shop::stock(prev.mode));
            }
            next.sorting_stock = self.sort_stock.is_some();
        } else {
            self.sort_stock = None;
        }
        *changed |= self.list != list;
        self.list = list;
    }
    pub fn can_confirm(&self) -> bool {
        if self.view.reading_question() {
            return self.view.shortcuts & crate::actions::CONFIRM != 0;
        }
        if self.view.group_targets != 0 && self.view.choice.is_none() {
            return self.view.ready && self.view.shortcuts & crate::actions::CONFIRM != 0;
        }
        if self.view.page == Page::List && self.view.choice.is_none() {
            match self.view.mode {
                crate::shop::SELL if self.view.shortcuts & crate::actions::NEXT == 0 => {
                    return self.view.ready
                        && self
                            .list
                            .as_ref()
                            .and_then(|l| l.entries.get(self.view.row as usize))
                            .is_some_and(|e| e.marker != crate::inventory::Marker::Unavailable)
                }
                crate::camp::PARTNER => {
                    return self.view.ready
                        && self
                            .list
                            .as_ref()
                            .is_some_and(|l| l.main_partner != Some(self.view.row))
                }
                crate::database::PARTNER_SKILLS
                | crate::journal::MODE
                | crate::fusion::CEREMONY
                | crate::status::QUICK
                | crate::status::DEMON
                | crate::status::HERO
                | crate::status::VIEW_HERO
                | crate::database::PROFILE
                | crate::database::SKILLS => return false,
                _ => {}
            }
        }
        self.view.ready
            && (self.view.choice.is_some()
                || self.view.page != Page::Load
                || self
                    .slots
                    .get(self.view.row as usize)
                    .and_then(Option::as_ref)
                    .is_some_and(|s| s.valid))
    }
}
