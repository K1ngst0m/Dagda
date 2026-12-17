use crate::game::{Game, Page, View};
use zakuro_core::services::hid::{InputState, PadState as Pad};

#[derive(Clone, Copy, Debug)]
pub enum Intent {
    Row(u8),
    Confirm,
    Back,
    Shortcut(Pad),
}
#[derive(Default)]
pub struct Navigation {
    release_title: bool,
    skill_side: i8,
    repeat_at: u64,
    turn_start: Option<u64>,
    target: Option<(u64, u8)>,
    pulse: Option<(u64, Pad, u64)>,
    next: u64,
    attempts: u8,
    typed: std::collections::VecDeque<(u64, u8)>,
}
pub const fn list_geometry(page: Page) -> (i32, i32, i32, i32) {
    match page {
        Page::List => (679, 153, 553, 39),
        Page::Title => (30, 593, 244, 62),

        _ => (10, 642, 252, 70),
    }
}
pub const PARTY_X: i32 = 31;
// The two skill panes share their vertical edges with the stat columns.
pub const INHERIT_WIDTH: i32 = 336;
pub const PARENT_X: i32 = PARTY_X + INHERIT_WIDTH + 10;
pub const RESULT_RIGHT: i32 = PARENT_X + INHERIT_WIDTH;
// Field skills and status tabs share a narrower sheet than fusion. Keep
// portrait space tied to the original camera, even at smaller HUD sizes.
pub const PARTY_SHEET: i32 = 588;
pub struct SheetLayout {
    pub scale: f32,
    pub left: f32,
    pub separate: bool,
}
pub fn sheet_layout(width: f32, height: f32, scale: f32, fusion: bool) -> SheetLayout {
    let (art_width, right, extent) = if fusion {
        (200., RESULT_RIGHT, 800.)
    } else {
        (210., PARTY_X + PARTY_SHEET, 780.)
    };
    let available = (width - height * (art_width / 240.)).max(width * 0.45);
    // Reserve the top nameplate (and parent number in fusion) and the
    // bottom page strip. Only the list moves when stats can fit beside it.
    let scale = scale.min(height / extent).min(available / right as f32);
    let spare = (available - right as f32 * scale).max(0.);
    let separate = spare >= height * 0.52;
    SheetLayout {
        scale,
        left: if separate || fusion {
            spare
        } else {
            spare * 0.5
        },
        separate,
    }
}

pub const BOOK_STATS_X: i32 = 462;
pub const BOOK_ART_X: i32 = 838;
// Reserve room for a wide bust between the compendium's title and
// page rails. Keep the hit targets, list and guest stat sheet in the
// same coordinate system when the columns have to fit a narrow window.
pub fn book_layout(width: f32, height: f32, scale: f32) -> (f32, f32) {
    let available = width - 0.76 * height.min(width / crate::projection::BASE);
    let scale = scale.min(available / BOOK_ART_X as f32);
    ((available - BOOK_ART_X as f32 * scale).max(0.) / 3., scale)
}

// Demon Data shares its three columns across Analyze, Skills and Profile.
// Its portrait can cross the title and footer, unlike the summon quote.
pub const DATA_STATS_X: i32 = 311;
pub const DATA_ART_X: i32 = 702;
pub fn data_layout(width: f32, height: f32, scale: f32) -> (f32, f32) {
    let room = width - (height * (220. / 240.)).min(width * 0.53);
    let scale = (scale * 1.06)
        .min(height / 720.)
        .min(room / DATA_ART_X as f32);
    ((room - DATA_ART_X as f32 * scale).max(0.) * 0.50, scale)
}

pub const PARTNER_LEFT: i32 = 22;
pub const PARTNER_WIDTH: i32 = 600;
pub const PARTNER_HELP: i32 = 562;
pub fn partner_cols(n: u8) -> u8 {
    if n <= 6 {
        n.clamp(1, 2)
    } else {
        3
    }
}
// Gaston's hand and Nozomi's sleeve reach just past halfway across the
// source screen. Keep the list to their left without scaling the portrait.
pub fn partner_layout(width: f32, height: f32, scale: f32) -> (f32, f32) {
    let room = width - (0.90 * height).min(0.54 * width);
    let extent = (PARTNER_LEFT + PARTNER_WIDTH) as f32;
    // On a tall screen the 16:9 canvas is width-constrained. Fit these
    // two columns against the actual height before testing the portrait edge.
    let scale = (scale * (height * 16. / (9. * width)).max(1.)).min(room / extent);
    ((room - extent * scale).max(0.) * 0.5, scale)
}
pub const PARTNER_KEYS: [(i32, i32, Pad, &str); 3] = [
    (PARTNER_LEFT + 10, 162, Pad::L, crate::i18n::SKILLS),
    (PARTNER_LEFT + 178, 162, Pad::R, crate::i18n::SKILLS),
    (
        PARTNER_LEFT + PARTNER_WIDTH - 204,
        194,
        Pad::A,
        crate::i18n::SET_MAIN,
    ),
];
pub const PARTY_RIGHT: i32 = 1249;
pub const PICKER_LABEL: i32 = 112;
pub const PICKER_STEP: i32 = 98;
pub const PICKER_WIDTH: i32 = PICKER_LABEL + 4 * PICKER_STEP - 5;
pub const PICKER_TOP: i32 = 515;
// 16 guest pixels at 80% of the normal three-pixel scale.
pub const PARTY_FOOT: f32 = 16. * 0.8 * 3.;
pub const PICKER_HELP: i32 = 452;
// Shared by the upper-screen quads, the host grid and pointer inversion.
// Give height freed by UI scaling to the stats above the grid. Limit the
// stretch on tall screens and at small UI scales.
pub fn party_origin(width: f32, height: f32, scale: f32) -> (f32, f32) {
    let extra = (width - height * 16. / 9.).max(0.);
    let margin = ((height - 860. * scale) * 0.5).max((PARTY_FOOT + 8. - 30.) * scale);
    (0.15 * extra, height - 720. * scale - margin)
}
pub const PARTY_PREVIEW: i32 = 410;
pub const CAMP_LEFT: i32 = 31;
pub const PARTY_COMMAND_WIDTH: i32 = PARTY_RIGHT - CAMP_LEFT;
pub const PARTY_COMMAND_TOP: i32 = 510;
pub fn camp_sidebar(view: View) -> bool {
    view.page == Page::Camp && matches!(view.mode, 1..=7 | 9 | 14)
}

pub fn unit_left(view: View) -> i32 {
    if view.swap_sheet {
        PARTY_X
    } else {
        604
    }
}

pub fn roster_slot(view: View, index: usize) -> (i32, i32) {
    if view.swap_sheet {
        let (x, y, _, _) = picker_cell(view, index);
        return (x, y);
    }
    let row = index as i32 / 4;
    let y = if row == 0 { 279 } else { 314 + row * 85 };
    (unit_left(view) + index as i32 % 4 * 162, y)
}

// Party and Stock keep the guest's four-column cursor, even when a source
// has been committed and only the four destinations still accept input.
fn picker_cell(view: View, index: usize) -> (i32, i32, i32, i32) {
    let rows = i32::from(view.overview_slots().div_ceil(4)).max(1);
    let step = if view.unit_zoom {
        (180 / rows).min(48)
    } else {
        60
    };
    (
        PARTY_X + PICKER_LABEL + index as i32 % 4 * PICKER_STEP,
        PICKER_TOP + index as i32 / 4 * step,
        PICKER_STEP - 5,
        step - 5,
    )
}

pub fn party_cell(view: View, index: usize) -> (i32, i32, i32, i32) {
    if view.swap_sheet {
        return picker_cell(view, index);
    }
    if view.unit_zoom {
        return compact_slot(view, index);
    }
    let (x, y) = roster_slot(view, index);
    (x, y, 159, 80)
}

pub fn compact_slot(view: View, index: usize) -> (i32, i32, i32, i32) {
    if view.swap_sheet {
        return picker_cell(view, index);
    }
    let row = index as i32 / 4;
    // Keep the upper portrait visible for short summon and swap grids.
    let offset = if matches!(view.mode, 4 | 26) || crate::fusion::combat::picking(view.mode) {
        47 * (5 - i32::from(view.overview_slots().div_ceil(4))).max(0)
    } else {
        0
    };
    (
        604 + index as i32 % 4 * 162,
        213 + offset + row * 47 + if row == 0 { 0 } else { 18 },
        159,
        43,
    )
}

pub fn teach_geometry(right: bool) -> (i32, i32, i32, i32) {
    (if right { 888 } else { 30 }, 112, 362, 38)
}
pub fn partner_prompt(view: View) -> bool {
    view.page == Page::List
        && view.mode == crate::camp::PARTNER
        && view.choice.is_some()
        && view.count == 2
}
// Story replies have no Back or Cancel action. Leave room for the
// speaker's face above them, even when there are three possible answers.
pub(crate) fn story_reply(view: View) -> bool {
    view.page == Page::Hidden
        && view.choice.is_some()
        && (2..=3).contains(&view.count)
        && crate::actions::enabled(view, Pad::A)
        && !crate::actions::enabled(view, Pad::B)
}

pub const MARKET_STOCK: (i32, i32, i32, i32) = (826, 177, 412, 34);
pub const CURRENT_BAR: (i32, i32, i32, i32) = (626, 105, 282, 98);
pub const CURRENT_ARROW: i32 = 39;
pub const GEAR_SLOTS: (i32, i32, i32, i32) = (425, 103, 809, 48);
// Shared by the recommendation table, command strip, help and pointer targets.
pub const CATHEDRAL: (i32, i32, i32) = (30, 296, 528);
pub fn cathedral(view: View) -> bool {
    view.page == Page::Camp && matches!(view.mode, 8 | 10 | 11)
}
// Lay out the live commands in reading order, six cells to a page.
// Translate only the visible cells, never the persistent skill inventory.
pub fn skill_cell(view: View, pos: u8) -> (i32, i32, i32, i32) {
    let lift = view.battle_lift();
    if view.short_skills() {
        // One column takes the place of the command tiles. The last row
        // stays just above the description, even for a single joint skill.
        return (
            960,
            642 - lift + (i32::from(pos) - i32::from(view.count)) * 40,
            300,
            40,
        );
    }
    (
        437 + i32::from(pos % 2) * 411,
        584 - lift + i32::from(pos / 2) * 40,
        396,
        40,
    )
}
// Never wrap horizontally into a different row. An incomplete final row
// remains reachable from either column, including across a page boundary.
fn grid_neighbor(row: u8, count: u8, cols: u8, side: i8) -> u8 {
    match side {
        1 if row % cols + 1 < cols && row + 1 < count => row + 1,
        -1 if row % cols != 0 => row - 1,
        2 if (row / cols + 1) * cols < count => (row + cols).min(count - 1),
        -2 if row >= cols => row - cols,
        _ => row,
    }
}
fn skill_hit(v: View, x: f32, y: f32) -> Option<Intent> {
    let start = v.skill_start;
    let visible = v.count.saturating_sub(start).min(6);
    if let Some(pos) = v.row.checked_sub(start).filter(|&p| p < visible) {
        let (l, t, w, _) = skill_cell(v, pos);
        if ((l - 16) as f32..(l + w) as f32).contains(&x)
            && ((t - 4) as f32..(t + 42) as f32).contains(&y)
        {
            return Some(Intent::Row(v.row));
        }
    }
    for pos in 0..visible {
        let (l, t, w, h) = skill_cell(v, pos);
        if (l as f32..(l + w) as f32).contains(&x) && (t as f32..(t + h) as f32).contains(&y) {
            return Some(Intent::Row(start + pos));
        }
    }
    if v.count > 6 && (1247.0..1269.0).contains(&x) {
        let y = y + v.battle_lift() as f32;
        if start > 0 && (584.0..604.0).contains(&y) {
            return Some(Intent::Row(v.row.saturating_sub(6)));
        }
        if start + visible < v.count && (682.0..702.0).contains(&y) {
            return Some(Intent::Row((v.row + 6).min(v.count - 1)));
        }
    }
    None
}
pub fn geometry(view: View) -> (i32, i32, i32, i32) {
    if view.swap_sheet && view.choice.is_some() {
        // The selected portrait stays on the right while the guest asks
        // whether to discard the skill order in its lower dialogue band.
        (PARTY_X + 15, 361, 370, 57)
    } else if view.page == Page::List
        && view.mode == crate::results::REPLACE
        && view.choice.is_some()
    {
        (467, 354, 297, 58)
    } else if view.page == Page::Whisper && view.choice.is_some() {
        // Between the two skill columns, above the demon's subtitle.
        (443, 344, 394, 57)
    } else if view.skill_change && view.choice.is_some() {
        (57, 312, 424, 58)
    } else if view.compendium() && view.choice.is_some() {
        (42, 376, BOOK_STATS_X - 42 - 36, 51)
    } else if partner_prompt(view) {
        // Use the vacated roster column. The guest question and Choose
        // badge below it have a different scale from the native panel.
        (PARTNER_LEFT, 423, PARTNER_WIDTH / 2, 53)
    } else if view.page == Page::Stats && view.choice.is_some() {
        // Between Nanashi's face and the two-line confirmation message.
        (824, 338, 394, 64)
    } else if view.speakers && view.page == Page::Hidden {
        // The actors and their own bubbles occupy the lower half of the room.
        (42, 90, 394, (232 / i32::from(view.count.max(1))).min(64))
    } else if view.page == Page::Battle && view.mode == 29 && view.choice.is_some() {
        let gap = (400 / i32::from(view.count.max(1))).min(50);
        (841, 487 - gap * i32::from(view.count), 394, gap)
    } else if view.page == Page::Save && view.mode == 11 && view.choice.is_some() && view.count == 2
    {
        // Use the space beside the question, above the guest Choose badge.
        (770, 548, 373, 54)
    } else if story_reply(view) {
        let gap = if view.count == 3 { 50 } else { 64 };
        (824, 489 - gap * i32::from(view.count), 394, gap)
    } else if view.choice.is_some() {
        let space = if view.page == Page::Hidden { 360 } else { 432 };
        let gap = (space / (view.count as i32).max(1)).min(64);
        // Leave the speaker's face above, and the subtitle box below.
        let h = gap * i32::from(view.count);
        let top = if view.page == Page::Hidden || crate::actions::speaking(view) {
            502 - h
        } else {
            316 - h / 2
        };
        (824, top, 394, gap)
    } else if view.page == Page::List && view.mode == crate::fusion::QUESTIONS {
        (46, 116, 540, 43)
    } else if view.page == Page::List && view.mode == crate::fusion::INHERIT {
        (PARTY_X + 14, 392, INHERIT_WIDTH - 28, 31)
    } else if view.page == Page::List && view.mode == crate::fusion::PARENTS {
        (PARENT_X + 14, 392, INHERIT_WIDTH - 28, 30)
    } else if view.page == Page::List && crate::fusion::search_page(view.mode) {
        (39, 106, 433, 39)
    } else if view.page == Page::List && view.mode == crate::inventory::MIKADO {
        (869, 230, 368, (301 / i32::from(view.count.max(1))).min(49))
    } else if view.page == Page::List && view.mode == crate::inventory::TERMINAL {
        // The system voice subtitle stays on screen while picking a destination.
        // Reserve room for the heading and two help lines above that subtitle.
        let rows = i32::from(view.count.max(1));
        let step = (336 / rows).min(42);
        (883, (408 - rows * step).min(161), 350, step)
    } else if view.page == Page::List && view.mode == crate::results::REPLACE {
        (815, 99, 424, 40)
    } else if view.page == Page::List && view.demon_data {
        (30, 155, DATA_STATS_X - 30 - 34, 39)
    } else if view.page == Page::List && view.mode == crate::database::ANALYZE {
        (42, 166, BOOK_STATS_X - 42 - 36, 37)
    } else if view.page == Page::List
        && (view.bag_sort || matches!(view.mode, 3 | crate::camp::APP))
    {
        (425, 103, 809, 42)
    } else if view.page == Page::List && crate::database::is_page(view.mode) {
        match view.mode {
            crate::database::PARTNER_SKILLS => (
                PARTNER_LEFT + 10,
                296,
                PARTNER_WIDTH - 20,
                (230 / i32::from(view.count.max(1))).min(57),
            ),
            crate::fusion::BOOK | crate::fusion::REGISTER | crate::fusion::PREVIOUS => {
                (42, 166, BOOK_STATS_X - 42 - 36, 37)
            }
            crate::fusion::RECOMMENDED => (699, 490 - 94 * i32::from(view.count.min(3)), 527, 94),
            mode if view.swap_sheet
                && (crate::database::skill_page(mode)
                    || matches!(
                        mode,
                        crate::status::ORDER | crate::status::EQUIPMENT | crate::database::PROFILE
                    )) =>
            {
                let width = if view.fusion_sheet {
                    RESULT_RIGHT - PARTY_X
                } else {
                    PARTY_SHEET
                };
                let h = match mode {
                    crate::status::ORDER => 31,
                    crate::database::PROFILE => 28,
                    _ => 35,
                };
                (PARTY_X + 15, 397, width - 30, h)
            }
            crate::status::EQUIPMENT => (654, 135, 519, 46),
            crate::status::ORDER => (675, (510 - 35 * i32::from(view.count)).min(322), 421, 35),
            mode if crate::database::skill_page(mode) => {
                (675, (488 - i32::from(view.count) * 35).min(322), 421, 35)
            }
            mode if crate::database::biography(mode) => (60, 170, 621, 36),
            crate::database::LOG => (617, 165, 594, 83),
            crate::database::INBOX => (53, 157, 469, 113),
            crate::database::NOTES | crate::database::TUTORIAL => (53, 157, 469, 45),
            _ => (638, 138, 571, 44),
        }
    } else if view.page == Page::Level {
        if view.partner_level {
            (47, 289, 510, 33)
        } else {
            // Keep the central portrait and the diagonal level-up banner clear.
            let rows = i32::from(view.count.max(1));
            let step = (228 / rows).min(34);
            (966, (376 - rows * step).min(245), 290, step)
        }
    } else if view.page == Page::Stats {
        (40, 339, 650, 48)
    } else if view.page == Page::Whisper {
        teach_geometry(view.mode != 4)
    } else if matches!(view.page, Page::Difficulty | Page::Audio) {
        let h = if view.page == Page::Audio { 88 } else { 56 };
        (410, 307 - h * view.count as i32 / 2, 460, h)
    } else if view.page == Page::List && view.mode == 106 && view.swap_sheet {
        (PARTY_X + 14, 346, PARTY_SHEET - 28, 38)
    } else if view.page == Page::List
        && (crate::inventory::gear_page(view.mode) || view.mode == 106)
    {
        // Keep the animated model's face and the live stat comparison clear.
        let rows = i32::from(view.count.clamp(1, 10));
        let h = (345 / rows).min(44);
        if view.sorting_stock {
            (51, 184, 417, h)
        } else {
            (721, 612 - h * rows, 515, h)
        }
    } else if view.page == Page::List && crate::shop::stock(view.mode) {
        MARKET_STOCK
    } else if view.page == Page::List && crate::shop::fitting(view.mode) {
        (704, 172, 212, 50)
    } else if view.page == Page::List && (crate::shop::APPRAISE..=139).contains(&view.mode) {
        (653, 192, 585, 37)
    } else if view.page == Page::List && view.mode == 2 {
        (PARTY_X + 14, 348, PARTY_SHEET - 28, 31)
    } else if view.page == Page::List && view.mode == crate::camp::PARTNER {
        let cols = partner_cols(view.count);
        let rows = i32::from(view.count.max(1).div_ceil(cols));
        (
            PARTNER_LEFT,
            284,
            PARTNER_WIDTH / i32::from(cols),
            272 / rows.max(3),
        )
    } else if view.page == Page::List && view.mode == crate::journal::MODE {
        (30, crate::journal::TOP + 50, 400, crate::journal::ROW_H)
    } else if view.page == Page::List && view.mode == 108 {
        (if view.count <= 2 { 45 } else { 100 }, 134, 270, 297)
    } else if view.page == Page::List && view.mode == crate::fusion::COMPACT {
        (39, 77, 555, 34)
    } else if view.page == Page::List && view.mode == crate::fusion::RECIPE {
        (669, 195, 570, 65)
    } else if view.page == Page::Camp {
        let count = (view.count as i32).max(1);
        if camp_sidebar(view) {
            let step = PARTY_COMMAND_WIDTH / count;
            (
                CAMP_LEFT + (PARTY_COMMAND_WIDTH - count * step) / 2,
                PARTY_COMMAND_TOP,
                step,
                111,
            )
        } else if cathedral(view) {
            let (x, y, width) = CATHEDRAL;
            let w = (width / count).min(160);
            (x + (width - w * count) / 2, y, w, 107)
        } else {
            let w = (1192 / count).min(174);
            (640 - w * count / 2, 509, w, 111)
        }
    } else if view.page == Page::Battle {
        let h = 46.min(500 / (view.count as i32).max(1));
        if view.mode == 8 {
            skill_cell(view, 0)
        } else if view.mode == 1 {
            let count = i32::from(view.count);
            let w = (524 / count.max(1)).min(83);
            (
                1262 - w * count,
                570 + (83 - w) - view.battle_lift(),
                w,
                w + 12,
            )
        } else if view.mode == 6 {
            // Keep the enemy portrait and the stat table visible above
            // the selector. The description ends above the tab buttons.
            (702, 532 - i32::from(view.count) * 36, 446, 36)
        } else if view.mode == 10 {
            (871, 615 - h * i32::from(view.count), 348, h)
        } else if view.mode == 19 {
            let count = i32::from(view.count.max(1));
            if view.target_strip {
                let w = (1060 / count).min(225);
                return (640 - w * count / 2, 660, w, 52);
            }
            let width = 620 / count;
            (315, 47, width, 46)
        } else {
            (925, 615 - h * view.count as i32, 317, h)
        }
    } else {
        list_geometry(view.page)
    }
}
pub fn difficulty_buttons(view: View) -> [(i32, i32, Intent, Pad, &'static str); 2] {
    let (x, y, w, _) = geometry(view);
    [
        (x + w - 260, y - 55, Intent::Back, Pad::B, crate::i18n::BACK),
        (
            x + w - 130,
            y - 55,
            Intent::Confirm,
            Pad::A,
            crate::i18n::OK,
        ),
    ]
}
pub fn prompt_keys(view: View) -> impl Iterator<Item = (i32, i32, Pad, &'static str)> {
    let (l, t, w, h) = geometry(view);
    let across = partner_prompt(view);
    let keys = crate::actions::choice_buttons(view)
        .filter(move |(k, _)| !across || view.reading_question() || *k == Pad::B);
    let below = t + h * i32::from(view.count) + 21;
    let (right, y) = if !across && view.page != Page::Hidden && below + 46 <= 540 {
        // Leave the character's face visible above transaction prompts.
        (l + w, below)
    } else if across {
        (
            if view.reading_question() {
                l + 2 * w
            } else {
                l + 2 * w + 148
            },
            t + (h - 46) / 2,
        )
    } else if !view.speakers && story_reply(view) {
        (l + w, 501)
    } else {
        (l + w, t - 66)
    };
    let left = keys
        .clone()
        .filter(|(k, _)| !across || *k != Pad::A)
        .count();
    let start = right - 130 * left as i32;
    keys.enumerate().map(move |(i, (key, label))| {
        let x = if across && key == Pad::A {
            l + 2 * w + 22
        } else {
            start + i as i32 * 130
        };
        (x, y, key, label)
    })
}
pub fn replacement_keys(view: View) -> impl Iterator<Item = (i32, i32, Pad, &'static str)> {
    let keys = crate::actions::choice_buttons(view);
    // The original Choose indicator occupies the bottom-right corner.
    let left = 1087 - 167 * keys.clone().count() as i32;
    keys.enumerate()
        .map(move |(i, (k, label))| (left + 167 * i as i32, 656, k, label))
}
pub fn district_keys(view: View) -> impl Iterator<Item = (i32, i32, Pad, &'static str)> {
    [
        (773, 141, Pad::Y, crate::i18n::MENU),
        (925, 147, Pad::B, crate::i18n::BACK),
        (1083, 156, Pad::A, crate::i18n::OK),
    ]
    .into_iter()
    .filter(move |&(_, _, key, _)| key != Pad::B || crate::actions::enabled(view, key))
}
pub fn hit_test(view: View, point: (f32, f32)) -> Option<Intent> {
    if !view.ready && !view.reading_question() {
        return None;
    }
    let (x, y) = point;
    if view.page == Page::List && view.mode == crate::inventory::MIKADO && view.choice.is_none() {
        if (649.0..704.0).contains(&y) {
            let (_, _, key, _) = district_keys(view)
                .find(|&(left, w, _, _)| (left as f32..(left + w) as f32).contains(&x))?;
            return Some(match key {
                Pad::A => Intent::Confirm,
                Pad::B => Intent::Back,
                _ => Intent::Shortcut(key),
            });
        }
        let (l, t, w, h) = geometry(view);
        let top = t + h * i32::from(view.row);
        if ((l - 18) as f32..(l + w) as f32).contains(&x)
            && ((top - 3) as f32..(top + h + 3) as f32).contains(&y)
        {
            return Some(Intent::Row(view.row));
        }
        if (l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + h * i32::from(view.count)) as f32).contains(&y)
        {
            return Some(Intent::Row(((y - t as f32) / h as f32) as u8));
        }
        return None;
    }
    if view.page == Page::List && view.mode == crate::fusion::CEREMONY && view.choice.is_none() {
        let (l, t, w) = crate::fusion::SKIP_BUTTON;
        return ((l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + 45) as f32).contains(&y))
        .then_some(Intent::Shortcut(Pad::X));
    }
    if y >= 620.
        && (view.page == Page::Whisper
            || view.page == Page::List && view.mode == crate::results::REPLACE)
    {
        return replacement_keys(view)
            .find(|(l, t, _, _)| {
                (*l as f32..(*l + 167) as f32).contains(&x)
                    && (*t as f32..(*t + 44) as f32).contains(&y)
            })
            .map(|(_, _, k, _)| match k {
                Pad::A => Intent::Confirm,
                Pad::B => Intent::Back,
                _ => Intent::Shortcut(k),
            });
    }
    if view.page == Page::Camp && view.choice.is_none() && crate::inventory::gear_page(view.mode) {
        let (l, t, w, h) = GEAR_SLOTS;
        if (l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + h * i32::from(view.count.min(7))) as f32).contains(&y)
        {
            return Some(Intent::Row(((y as i32 - t) / h) as u8));
        }
    }
    for (l, t, w, key, _) in crate::actions::camp_keys(view) {
        if (l as f32..(l + w) as f32).contains(&x) && (t as f32..(t + 42) as f32).contains(&y) {
            return Some(Intent::Shortcut(key));
        }
    }
    if view.prompt_controls() {
        for (l, t, key, _) in prompt_keys(view) {
            if (l as f32..(l + 130) as f32).contains(&x) && (t as f32..(t + 46) as f32).contains(&y)
            {
                return Some(if key == Pad::A {
                    Intent::Confirm
                } else {
                    Intent::Shortcut(key)
                });
            }
        }
    }
    if !view.ready {
        return None;
    }
    if view.page == Page::Difficulty && view.choice.is_none() {
        for (l, t, intent, _, _) in difficulty_buttons(view) {
            if (l as f32..(l + 130) as f32).contains(&x) && (t as f32..(t + 44) as f32).contains(&y)
            {
                return Some(intent);
            }
        }
    }
    if view.page == Page::Offline {
        if view.mode == 3 {
            return dlc_buttons(view).find_map(|(left, key, _)| {
                ((left as f32..(left + 250) as f32).contains(&x) && (449.0..491.0).contains(&y))
                    .then_some(Intent::Shortcut(key))
            });
        }
        return ((508.0..772.0).contains(&x) && (413.0..472.0).contains(&y))
            .then_some(Intent::Back);
    }
    if view.item_scroll
        && view.count != 0
        && view.choice.is_none()
        && matches!(
            (view.page, view.mode),
            (Page::List, crate::database::INBOX) | (Page::Battle, 10)
        )
    {
        let (l, t, w, h) = geometry(view);
        if ((l + w) as f32..(l + w + 33) as f32).contains(&x) {
            let bottom = t + h * i32::from(view.count);
            if (t as f32..(t + 32) as f32).contains(&y) {
                return Some(Intent::Shortcut(Pad::UP));
            }
            if ((bottom - 32) as f32..bottom as f32).contains(&y) {
                return Some(Intent::Shortcut(Pad::DOWN));
            }
        }
    }
    if matches!(view.page, Page::Battle | Page::Units)
        && view.mode < crate::fusion::FIRST
        && (view.choice.is_none() || crate::actions::speaking(view))
    {
        if view.opening_skills || view.battle_bar() && view.mode == 23 {
            return None;
        }
        for (l, t, key, _) in crate::actions::actions(view) {
            if (l as f32..(l + crate::actions::key_width(view)) as f32).contains(&x)
                && (t as f32..(t + 47) as f32).contains(&y)
            {
                return Some(if key == Pad::A {
                    Intent::Confirm
                } else if key == Pad::B && crate::actions::command_menu(view) {
                    Intent::Back
                } else {
                    Intent::Shortcut(key)
                });
            }
        }
        if crate::actions::speaking(view) && view.choice.is_none() {
            return None;
        }
        if view.count == 0 {
            return None;
        }
        if view.page == Page::Battle && view.mode == 10 && view.choice.is_none() {
            let (l, t, w, h) = geometry(view);
            // The selected plate overlaps its neighbors and extends beyond the grid.
            let top = t + h * i32::from(view.row);
            if ((l - 18) as f32..(l + w) as f32).contains(&x)
                && ((top - 3) as f32..(top + h + 3) as f32).contains(&y)
            {
                return Some(Intent::Row(view.row));
            }
        }
        if view.skill_grid() {
            return skill_hit(view, x, y);
        }
        if view.page == Page::Battle && matches!(view.mode, 1 | 19) && view.choice.is_none() {
            let (l, t, w, h) = geometry(view);
            if (l as f32..(l + w * i32::from(view.count)) as f32).contains(&x) {
                let row = ((x as i32 - l) / w) as u8;
                let raised =
                    view.target_strip && (view.row == row || view.group_targets & (1 << row) != 0);
                let top = if raised { t - 6 } else { t };
                if !(top as f32..(t + h) as f32).contains(&y) {
                    return None;
                }
                if view.mode == 19 && view.group_targets != 0 {
                    return (view.group_targets & (1 << row) != 0).then_some(Intent::Confirm);
                }
                return Some(Intent::Row(row));
            }
            if view.mode == 19 {
                return None;
            }
        }
        if view.partner_line {
            return None;
        }
        if crate::actions::command_menu(view) {
            return None;
        }
        if !view.swap_sheet
            && view.choice.is_none()
            && (632.0..707.0).contains(&y)
            && (860.0..1250.0).contains(&x)
        {
            if view.page == Page::Battle && matches!(view.mode, 6 | 8 | 19)
                || view.page == Page::Units && view.mode == crate::fusion::combat::PLACE
            {
                return None;
            }
            let (btn, intent) = if x > 1050. {
                (Pad::A, Intent::Confirm)
            } else {
                (Pad::B, Intent::Back)
            };
            return crate::actions::enabled(view, btn).then_some(intent);
        }
    }
    if view.page == Page::Level && view.choice.is_none() {
        use crate::dialogue::*;
        let (l, t) = origin(view);
        let pos = x - l as f32;
        let dy = y - t as f32;
        if (0.0..49.0).contains(&dy) && pos >= 0. {
            return actions(view.mode)
                .nth((pos / width(view.mode) as f32) as usize)
                .map(|(button, _)| Intent::Shortcut(button));
        }
        let (l, t, w, h) = geometry(view);
        if (l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + h * view.count as i32) as f32).contains(&y)
        {
            return Some(Intent::Row(((y - t as f32) / h as f32) as u8));
        }
        return None;
    }
    if view.page == Page::Dialogue && view.choice.is_none() {
        use crate::dialogue::*;
        let (l, t) = origin(view);
        let pos = x - l as f32;
        let y = y - t as f32;
        if (0.0..49.0).contains(&y)
            && pos >= 0.
            && pos < width(view.mode) as f32 * view.count as f32
        {
            return Some(Intent::Row((pos / width(view.mode) as f32) as u8));
        }
        return None;
    }
    if view.page == Page::Name && view.choice.is_none() {
        return crate::name::hit(x, y).map(Intent::Row);
    }
    let (l, t, w, h) = geometry(view);
    if partner_prompt(view) {
        return ((l as f32..(l + 2 * w) as f32).contains(&x)
            && (t as f32..(t + h) as f32).contains(&y))
        .then(|| Intent::Row(((x as i32 - l) / w) as u8));
    }
    if view.choice.is_none() && view.page == Page::List && view.mode == crate::camp::PARTNER {
        let columns = partner_cols(view.count);
        let cols = i32::from(columns);
        if (l as f32..(l + cols * w) as f32).contains(&x)
            && (t as f32..(t + h * i32::from(view.count.div_ceil(columns))) as f32).contains(&y)
        {
            let i = cols * ((y as i32 - t) / h) + (x as i32 - l) / w;
            return (i < i32::from(view.count)).then_some(Intent::Row(i as u8));
        }
        return PARTNER_KEYS
            .into_iter()
            .find(|&(x0, width, _, _)| {
                (x0 as f32..(x0 + width) as f32).contains(&x)
                    && ((PARTNER_HELP + 12) as f32..(PARTNER_HELP + 62) as f32).contains(&y)
            })
            .map(|(_, _, key, _)| {
                if key == Pad::A {
                    Intent::Confirm
                } else {
                    Intent::Shortcut(key)
                }
            });
    }
    if view.choice.is_none()
        && view.page == Page::List
        && (crate::shop::APPRAISE..=139).contains(&view.mode)
    {
        let within = y - crate::shop::bar_top(view.mode) as f32;
        let in_bar = (3.0..68.0).contains(&within);
        if crate::shop::choosing(view.mode) {
            let x = if in_bar {
                x - crate::shop::shift(view.mode) as f32
            } else {
                x
            };
            return match (x, y) {
                (465.0..540.0, _) if in_bar && !view.confirming => {
                    Some(Intent::Shortcut(Pad::DOWN))
                }
                (774.0..846.0, _) if in_bar && !view.confirming => Some(Intent::Shortcut(Pad::UP)),
                (860.0..1050.0, 635.0..707.0) => Some(Intent::Back),
                (1050.0..1250.0, 635.0..707.0) => Some(Intent::Confirm),
                _ => None,
            };
        }
        if crate::shop::browsing(view.mode) {
            if let Some((_, _, _, key, _)) =
                crate::actions::shop_keys(view).find(|&(left, top, w, _, _)| {
                    (left as f32..(left + w) as f32).contains(&x)
                        && (top as f32..(top + 42) as f32).contains(&y)
                })
            {
                return Some(Intent::Shortcut(key));
            }
            if view.shortcuts & crate::actions::NEXT != 0 {
                return ((1050.0..1250.0).contains(&x) && (635.0..707.0).contains(&y))
                    .then_some(Intent::Confirm);
            }
            if view.shop_current {
                let (l, t, w, h) = CURRENT_BAR;
                if (l as f32..(l + w) as f32).contains(&x)
                    && (t as f32..(t + h) as f32).contains(&y)
                {
                    return Some(if x < (l + CURRENT_ARROW) as f32 {
                        Intent::Shortcut(Pad::UP)
                    } else if x >= (l + w - CURRENT_ARROW) as f32 {
                        Intent::Shortcut(Pad::DOWN)
                    } else {
                        Intent::Confirm
                    });
                }
                return match (x, y) {
                    (860.0..1050.0, 635.0..707.0) => Some(Intent::Back),
                    (1050.0..1250.0, 635.0..707.0) => Some(Intent::Confirm),
                    _ => None,
                };
            }
        }
    }
    if view.choice.is_none() && view.page == Page::List && view.mode == crate::journal::MODE {
        if (l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + i32::from(view.count) * h) as f32).contains(&y)
        {
            return Some(Intent::Row(((y - t as f32) / h as f32) as u8));
        }
        return crate::journal::buttons(view.shortcuts)
            .find(|&(left, top, width, _, _)| {
                (left as f32..(left + width) as f32).contains(&x)
                    && ((top - 30) as f32..(top + 12) as f32).contains(&y)
            })
            .map(|(_, _, _, key, _)| {
                if key == Pad::B {
                    Intent::Back
                } else {
                    Intent::Shortcut(key)
                }
            });
    }
    if view.choice.is_none() && view.page == Page::List && crate::database::is_page(view.mode) {
        let actions = crate::database::actions(view.mode);
        let (left, top) = crate::database::action_origin(view);
        let (left, top) = (left as f32, top as f32);
        if (top..top + 50.).contains(&y) && (left..1250.).contains(&x) {
            return actions
                .get(((x - left) / 155.) as usize)
                .map(|&(key, _)| match key {
                    Pad::A => Intent::Confirm,
                    Pad::B => Intent::Back,
                    _ => Intent::Shortcut(key),
                });
        }
        if view.mode == crate::database::LOG || crate::database::biography(view.mode)
            // Party detail tabs put their actions above the list.
            || (!view.swap_sheet && y >= 630.)
        {
            return None;
        }
    }
    // The components are a read-only recipe, not a cursor.
    if view.page == Page::List && view.choice.is_none() && view.mode == crate::fusion::RECIPE {
        return match (x, y) {
            (875.0..1050.0, 635.0..705.0) => Some(Intent::Back),
            (1050.0..1250.0, 635.0..705.0) => Some(Intent::Confirm),
            _ => None,
        };
    }
    // The active strip covers several pixels of its neighbours.
    // Route those clicks to the topmost row before ordinary row division.
    if view.choice.is_none()
        && view.row < view.count
        && (view.page == Page::Whisper
            || (view.page == Page::Battle && !matches!(view.mode, 1 | 8 | 19))
            || (view.page == Page::List
                && !matches!(
                    view.mode,
                    crate::database::PARTNER_SKILLS
                        | crate::journal::MODE
                        | crate::camp::PARTNER
                        | 108
                        | crate::results::REPLACE
                )))
    {
        let top = t + h * i32::from(view.row);
        if ((l - 18) as f32..(l + w) as f32).contains(&x)
            && ((top - 3) as f32..(top + h + 3) as f32).contains(&y)
        {
            return Some(Intent::Row(view.row));
        }
    }
    if view.choice.is_none() && view.page == Page::List && crate::fusion::search_page(view.mode) {
        if (l as f32..(l + w) as f32).contains(&x)
            && (t as f32..(t + h * i32::from(view.count)) as f32).contains(&y)
        {
            return Some(Intent::Row(((y - t as f32) / h as f32) as u8));
        }
        if (449.0..509.0).contains(&y) {
            return match x {
                30.0..220.0 if view.mode == crate::fusion::SEARCH => Some(Intent::Shortcut(Pad::X)),
                220.0..483.0 if view.mode == crate::fusion::SEARCH => {
                    Some(Intent::Shortcut(Pad::Y))
                }
                838.0..1040.0 => Some(Intent::Back),
                1040.0..1250.0 => Some(Intent::Confirm),
                _ => None,
            };
        }
        return None;
    }
    if view.choice.is_none() && view.page == Page::List && view.mode == 108 {
        if (l as f32..(l + w * i32::from(view.count)) as f32).contains(&x)
            && (t as f32..(t + h) as f32).contains(&y)
        {
            return Some(Intent::Row(((x - l as f32) / w as f32) as u8));
        }
        return match (x, y) {
            (875.0..1050.0, 635.0..705.0) => Some(Intent::Back),
            (1050.0..1250.0, 635.0..705.0) => Some(Intent::Confirm),
            _ => None,
        };
    }
    if view.choice.is_none() && view.page == Page::Units {
        if matches!(
            view.mode,
            crate::fusion::FIRST..=crate::fusion::COMPACT_SECOND
        ) {
            let (l, t, w, h, cap) = crate::fusion::grid(view.mode, view.count);
            if (l as f32..(l + 4 * w) as f32).contains(&x)
                && (t as f32..(t + h * i32::from(cap.min(view.count).div_ceil(4))) as f32)
                    .contains(&y)
            {
                let col = (x as i32 - l) / w;
                let row = (y as i32 - t) / h;
                let index = (row * 4 + col) as u8
                    + if row == 0 || cap == 28 {
                        0
                    } else {
                        view.row.saturating_sub(4) / 8 * 8
                    };
                return (index < view.count).then_some(Intent::Row(index));
            }
            if (617.0..672.0).contains(&y) && (l as f32..(l + 4 * w) as f32).contains(&x) {
                return Some(Intent::Shortcut(
                    crate::fusion::SHORTCUTS[(x as usize - l as usize) / w as usize].0,
                ));
            }
        } else if view.unit_zoom {
            for i in 0..view.count.min(28) {
                let (l, t, w, h) = compact_slot(view, i as usize);
                if (l as f32..(l + w) as f32).contains(&x)
                    && (t as f32..(t + h) as f32).contains(&y)
                {
                    if view.group_targets == 0 {
                        return Some(Intent::Row(i));
                    }
                    return (view.group_targets & (1 << i) != 0).then_some(Intent::Confirm);
                }
            }
        } else {
            let offset = view.stock_offset();
            for i in 0..12 {
                let (l, t, width, height) = party_cell(view, i);
                if (l as f32..(l + width) as f32).contains(&x)
                    && (t as f32..(t + height) as f32).contains(&y)
                {
                    let index = i as u8 + if i < 4 { 0 } else { offset };
                    if index >= view.count {
                        return None;
                    }
                    if view.group_targets != 0 {
                        return (view.group_targets & (1 << index) != 0).then_some(Intent::Confirm);
                    }
                    return Some(Intent::Row(index));
                }
            }
        }
        if view.swap_sheet {
            return None;
        }
        return match (x, y) {
            (875.0..1050.0, 635.0..705.0) => Some(Intent::Back),
            (1050.0..1250.0, 635.0..705.0) => Some(Intent::Confirm),
            _ => None,
        };
    }

    if view.choice.is_none()
        && matches!(
            view.page,
            Page::Camp | Page::Title | Page::Load | Page::Save
        )
    {
        if (l as f32..(l + w * view.count as i32) as f32).contains(&x)
            && (t as f32..(t + h) as f32).contains(&y)
        {
            return Some(Intent::Row(((x - l as f32) / w as f32) as u8));
        }
        if matches!(view.page, Page::Load | Page::Save) {
            return match (x, y) {
                (930.0..=1065.0, 0.0..=45.0) => Some(Intent::Back),
                (1088.0..=1243.0, 0.0..=45.0) => Some(Intent::Confirm),
                _ => None,
            };
        }
        if cathedral(view) {
            let (l, t, w) = CATHEDRAL;
            if (l as f32..(l + w) as f32).contains(&x)
                && ((t + 158) as f32..(t + 209) as f32).contains(&y)
            {
                return Some(if x < (l + w / 2) as f32 {
                    Intent::Back
                } else {
                    Intent::Confirm
                });
            }
            return None;
        }
        if view.page == Page::Title || camp_sidebar(view) {
            return None;
        }
    } else if !(view.page == Page::Battle && matches!(view.mode, 1 | 8) && view.choice.is_none())
        && (l as f32..(l + w) as f32).contains(&x)
        && (t as f32..(t + view.count as i32 * h) as f32).contains(&y)
    {
        return Some(Intent::Row(((y - t as f32) / h as f32) as u8));
    }
    if view.choice.is_none()
        && view.page != Page::Difficulty
        && !(view.page == Page::Battle && matches!(view.mode, 6 | 8 | 19))
        && (632.0..707.0).contains(&y)
        && (860.0..1250.0).contains(&x)
    {
        if x > 1050. {
            return Some(Intent::Confirm);
        }
        if view.page != Page::Title {
            return Some(Intent::Back);
        }
    }
    None
}
pub fn dlc_buttons(v: View) -> impl Iterator<Item = (i32, Pad, &'static str)> {
    use crate::i18n::*;
    let keys = if v.confirming {
        [
            (Pad::A, APPLY_AND_RESTART),
            (Pad::B, CANCEL),
            (Pad::empty(), ""),
        ]
    } else if v.count == 3 {
        [(Pad::A, DLC_REPLACE), (Pad::X, DLC_REMOVE), (Pad::B, CLOSE)]
    } else if v.count == 2 {
        [(Pad::A, DLC_CHOOSE), (Pad::B, CLOSE), (Pad::empty(), "")]
    } else {
        [(Pad::B, CLOSE), (Pad::empty(), ""), (Pad::empty(), "")]
    };
    let left = 515 - 135 * (i32::from(v.count) - 1);
    keys.into_iter()
        .take(v.count.into())
        .enumerate()
        .map(move |(i, (key, label))| (left + i as i32 * 270, key, label))
}

impl Navigation {
    /// A click selects. Confirming the same row requires a new command against the current view.
    pub fn command(&mut self, game: &Game, observed: View, intent: Intent, tick: u64) -> bool {
        if observed != game.view {
            return false;
        }
        if !observed.ready {
            if !observed.reading_question() {
                return false;
            }
            let key = match intent {
                Intent::Row(_) => return false,
                Intent::Confirm => Pad::A,
                Intent::Back => Pad::B,
                Intent::Shortcut(k) => k,
            };
            if !crate::actions::choice_buttons(observed).any(|(k, _)| k == key) {
                return false;
            }
        }
        let key = match intent {
            Intent::Row(index) if index >= observed.count => return false,
            Intent::Row(i) if observed.page == Page::Dialogue && observed.choice.is_none() => {
                let Some((k, _)) = crate::dialogue::actions(observed.mode).nth(i as usize) else {
                    return false;
                };
                k
            }
            Intent::Row(index) if index != observed.choice.unwrap_or(observed.row) => {
                self.target = Some((observed.epoch, index));
                self.attempts = 0;
                return true;
            }
            Intent::Row(_) if observed.page == Page::Level => return false,
            Intent::Shortcut(key) => key,
            Intent::Back => Pad::B,
            Intent::Confirm | Intent::Row(_) => {
                if tick < self.next || !game.can_confirm() {
                    return false;
                }
                Pad::A
            }
        };
        self.target = None;
        self.pulse = Some((observed.epoch, key, tick + 4));
        self.next = tick + 10;
        true
    }

    // These two hardware workflows require a second cartridge or the
    // handheld storefront. Keep their input local, including held buttons
    // and the tail of a synthetic click. Console mode bypasses Navigation.
    pub fn title_services(&mut self, game: &mut Game, input: &mut InputState) {
        let v = game.view;
        let held = input.buttons.intersects(Pad::A | Pad::B | Pad::X);
        if self.release_title {
            self.release_title = held;
            *input = InputState::default();
            return;
        }
        if v.page == Page::Offline {
            if held {
                let dlc = &mut game.dlc;
                if v.mode != 3 || v.count == 1 || input.buttons.contains(Pad::B) {
                    if !dlc.confirming {
                        game.title_notice = None;
                    }
                    dlc.confirming = false;
                    dlc.error = None;
                } else if input.buttons.contains(Pad::A) {
                    dlc.change = Some(if dlc.confirming {
                        crate::dlc::Change::Remove
                    } else {
                        crate::dlc::Change::Select
                    });
                } else if v.count == 3 && input.buttons.contains(Pad::X) {
                    dlc.confirming = true;
                    dlc.error = None;
                }
                self.release_title = true;
            }
            *input = InputState::default();
        } else if v.page == Page::Title
            && v.choice.is_none()
            && matches!(v.row, 3 | 4)
            && input.buttons.contains(Pad::A)
        {
            if v.ready {
                game.title_notice = Some(v.row);
            }
            self.release_title = true;
            *input = InputState::default();
        }
    }
    pub fn type_name(&mut self, game: &Game, s: &str) {
        let Some(name) = game.name.as_ref() else {
            return;
        };
        for c in s.chars() {
            if self.typed.len() >= 9 {
                break;
            }
            if let Some(id) = name.key(c) {
                self.typed.push_back((game.view.epoch, id));
            }
        }
    }
    // A horizontal press in the two-column picker selects the corresponding
    // absolute row via the normal guest cursor. Holding does not enqueue a
    // second move when the guest scrolls. Raw HID replay bypasses Navigation.
    fn grid_move(&mut self, game: &Game, input: &mut InputState, tick: u64) {
        let v = game.view;
        let partners = v.page == Page::List && v.mode == crate::camp::PARTNER && v.choice.is_none();
        if !partners && (!v.skill_grid() || v.short_skills()) {
            self.skill_side = 0;
            return;
        }
        let axis = |pos, neg, value: f32| {
            i8::from(input.buttons.intersects(pos) || value > 0.55)
                - i8::from(input.buttons.intersects(neg) || value < -0.55)
        };
        let dx = axis(
            Pad::RIGHT | Pad::CIRCLE_RIGHT,
            Pad::LEFT | Pad::CIRCLE_LEFT,
            input.circle_x,
        );
        let dy = axis(
            Pad::DOWN | Pad::CIRCLE_DOWN,
            Pad::UP | Pad::CIRCLE_UP,
            -input.circle_y,
        );
        let side = if dx != 0 && (dy == 0 || input.circle_x.abs() > input.circle_y.abs()) {
            dx
        } else {
            dy * 2
        };
        input.buttons.remove(
            Pad::LEFT
                | Pad::RIGHT
                | Pad::UP
                | Pad::DOWN
                | Pad::CIRCLE_LEFT
                | Pad::CIRCLE_RIGHT
                | Pad::CIRCLE_UP
                | Pad::CIRCLE_DOWN,
        );
        input.circle_x = 0.;
        input.circle_y = 0.;
        let fresh = side != self.skill_side;
        self.skill_side = side;
        if side == 0 || !input.buttons.is_empty() || !v.ready || !fresh && tick < self.repeat_at {
            return;
        }
        self.repeat_at = tick + if fresh { 22 } else { 8 };
        let row = self
            .target
            .filter(|&(epoch, _)| epoch == v.epoch)
            .map_or(v.row, |(_, i)| i);
        let columns = if partners { partner_cols(v.count) } else { 2 };
        let dest = grid_neighbor(row, v.count, columns, side);
        if dest != row {
            self.target = (dest != v.row).then_some((v.epoch, dest));
            self.attempts = 0;
            self.pulse = None;
        }
    }
    /// Stage one native step for each visible move. Issuing a chain of
    /// key presses plays extra cues and loads the intermediate portraits.
    pub fn prepare_grid_move(
        &mut self,
        game: &Game,
        m: &mut zakuro_core::memory::Memory,
        input: &mut InputState,
        tick: u64,
    ) {
        let v = game.view;
        let Some((epoch, target)) = self.target else {
            return;
        };
        let Some((_, button, end)) = self.pulse else {
            return;
        };
        if epoch != v.epoch
            || end != tick + 2
            || !v.ready
            || v.choice.is_some()
            || target >= v.count
            || target == v.row
        {
            return;
        }
        if v.skill_grid() && target.abs_diff(v.row) > 1 && button.intersects(Pad::DOWN | Pad::UP) {
            crate::battle::seek_skill(m, game.command_ptr, v.row, v.count, target);
        } else if v.page == Page::List
            && v.mode == crate::camp::PARTNER
            && !(v.row / 4 == target / 4 && v.row.abs_diff(target) == 1)
            && v.row.abs_diff(target) != 4
        {
            if let Some(key) = crate::camp::seek_partner(m, v.row, v.count, target) {
                input.buttons.remove(button);
                input.buttons.insert(key);
                self.pulse = Some((epoch, key, end));
            }
        }
    }
    pub fn hold_grid(&self, v: View) -> bool {
        v.skill_grid() && self.turn_start.is_some()
            || (v.skill_grid()
                || v.page == Page::List && v.mode == crate::camp::PARTNER && v.choice.is_none())
                && self
                    .target
                    .is_some_and(|(epoch, index)| epoch == v.epoch && index != v.row)
    }
    pub fn apply(&mut self, game: &Game, input: &mut InputState, tick: u64) {
        let v = game.view;
        // Mode 17 ends a turn announcement. Mode 23 hands off after Next. The automatic skill
        // menu passes through 9 just like an explicit Skill selection does.
        if v.page != Page::Battle || crate::actions::speaking(v) || v.choice.is_some() {
            self.turn_start = None;
        } else if matches!(v.mode, 17 | 23) {
            self.turn_start = Some(tick);
        } else if let Some(start) = self.turn_start {
            if !matches!(v.mode, 9 | 8) || tick - start > 10 {
                self.turn_start = None;
            } else if v.skill_grid() {
                input.buttons = Pad::B;
                input.circle_x = 0.;
                input.circle_y = 0.;
            }
        }
        self.grid_move(game, input, tick);
        if (v.skill_grid() || v.page == Page::List && v.mode == crate::camp::PARTNER)
            && self
                .target
                .is_some_and(|(epoch, index)| epoch == v.epoch && index != v.row)
        {
            // A jump can span several guest cursor moves. A rapid confirm
            // must never fire the intermediate skill.
            input.buttons.remove(Pad::A);
        }
        if (matches!(v.page, Page::Title | Page::Load | Page::Save) && v.choice.is_none())
            || partner_prompt(v)
        {
            for (key, alt) in [(Pad::RIGHT, Pad::DOWN), (Pad::LEFT, Pad::UP)] {
                if input.buttons.contains(key) {
                    input.buttons.remove(key);
                    input.buttons.insert(alt);
                }
            }
        }
        if !input.buttons.is_empty() || input.circle_x != 0. || input.circle_y != 0. {
            self.pulse = None;
            self.target = None;
        }
        if !input.buttons.is_empty() || v.page != Page::Name || v.choice.is_some() {
            self.typed.clear();
        }
        if let Some(&(epoch, key)) = self.typed.front() {
            if epoch != v.epoch {
                self.typed.clear();
            } else if v.ready && tick >= self.next {
                if v.row == key {
                    self.typed.pop_front();
                    self.target = None;
                    self.pulse = Some((epoch, Pad::A, tick + 4));
                    self.next = tick + 8;
                } else if self.target != Some((epoch, key)) {
                    self.target = Some((epoch, key));
                    self.attempts = 0;
                }
            }
        }
        if let Some((epoch, index)) = self.target {
            if epoch != v.epoch || index == v.choice.unwrap_or(v.row) || self.attempts > v.count {
                self.target = None
            } else if v.ready && tick >= self.next {
                let forward = index > v.choice.unwrap_or(v.row);
                let button = if v.page == Page::Name && v.choice.is_none() {
                    crate::name::button(v.row, index)
                } else if (v.page == Page::Units
                    || v.page == Page::List && v.mode == crate::camp::PARTNER)
                    && v.choice.is_none()
                {
                    match (v.row / 4 == index / 4, forward) {
                        (true, true) => Pad::RIGHT,
                        (true, false) => Pad::LEFT,
                        (false, true) => Pad::DOWN,
                        (false, false) => Pad::UP,
                    }
                } else {
                    match (
                        v.choice.is_none()
                            && ((v.page == Page::List && v.mode == 108)
                                || v.page == Page::Camp
                                || (v.page == Page::Battle
                                    && matches!(v.mode, 1 | 6 | 19 | 22 | 34 | 45))),
                        forward,
                    ) {
                        (true, true) => Pad::RIGHT,
                        (true, false) => Pad::LEFT,
                        (false, true) => Pad::DOWN,
                        (false, false) => Pad::UP,
                    }
                };
                let grid = v.skill_grid() || v.page == Page::List && v.mode == crate::camp::PARTNER;
                self.pulse = Some((epoch, button, tick + if grid { 2 } else { 4 }));
                self.attempts += 1;
                self.next = tick
                    + if grid {
                        4
                    } else if v.page == Page::Name {
                        8
                    } else {
                        14
                    };
            }
        }
        if let Some((epoch, key, end)) = self.pulse {
            if epoch == v.epoch && tick < end {
                input.buttons |= key
            } else {
                self.pulse = None
            }
        }
        if v.page == Page::Load && v.mode == 4 && !game.can_confirm() {
            input.buttons.remove(Pad::A)
        }
        input.touch = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn party_order_waits_for_the_answer_cursor_and_keeps_the_portrait_clear() {
        let mut v = View {
            page: Page::List,
            mode: crate::status::ORDER,
            choice: Some(0),
            count: 2,
            swap_sheet: true,
            ..Default::default()
        };
        let (x, y, w, h) = geometry(v);
        assert!(x + w < PARTY_RIGHT && y + h * 2 < 500);
        assert!(v.reading_question());
        assert!(hit_test(v, (x as f32 + 20., y as f32 + 25.)).is_none());
        v.ready = true;
        assert!(!v.reading_question());
        assert!(matches!(
            hit_test(v, (x as f32 + 20., (y + h + 20) as f32)),
            Some(Intent::Row(1))
        ));
        assert!(hit_test(v, (975., 310.)).is_none());
    }
    #[test]
    fn party_sheet_maps_full_stock_and_retains_the_selected_page() {
        let mut v = View {
            page: Page::Units,
            mode: 26,
            count: 28,
            stock: Some((24, 24)),
            swap_sheet: true,
            ready: true,
            ..View::default()
        };
        for zoom in [false, true] {
            v.unit_zoom = zoom;
            for n in 0..28 {
                v.row = n;
                let i = n.saturating_sub(v.stock_offset());
                let (x, y, w, h) = party_cell(v, usize::from(i));
                assert!(x >= PARTY_X && x + w <= PARTY_RIGHT && y + h <= 695);
                for (xx, yy) in [(x, y), (x + w - 1, y + h - 1)] {
                    assert!(
                        matches!(hit_test(v,(xx as f32, yy as f32)), Some(Intent::Row(r)) if r==n)
                    );
                }
                assert!(hit_test(v, ((x + w) as f32, y as f32)).is_none());
            }
        }
        v.unit_zoom = false;
        v.stock_source = Some(22);
        v.count = 4;
        v.row = 1;
        assert_eq!(v.stock_offset(), 16);
        for zoom in [false, true] {
            v.unit_zoom = zoom;
            for i in 0..4 {
                let (x, y, w, h) = party_cell(v, i);
                assert!(
                    matches!(hit_test(v,((x+w/2) as f32,(y+h/2) as f32)),Some(Intent::Row(n)) if n as usize == i)
                );
            }
            // Neither a hidden reserve nor the read-only source strip is clickable.
            for i in 4..12 {
                let (x, y, w, h) = party_cell(v, i);
                assert!(hit_test(v, ((x + w / 2) as f32, (y + h / 2) as f32)).is_none());
            }
            assert!(hit_test(v, (188., 604.)).is_none());
        }
    }
    #[test]
    fn zoomed_single_targeting_retains_the_absolute_cursor() {
        let v = View {
            page: Page::Units,
            mode: 2,
            count: 28,
            unit_zoom: true,
            row: 13,
            ready: true,
            ..View::default()
        };
        for i in 0..28 {
            let (x, y, w, h) = compact_slot(v, i);
            assert!(
                matches!(hit_test(v, ((x+w/2) as f32,(y+h/2) as f32)),Some(Intent::Row(row)) if row as usize == i)
            );
            assert!(hit_test(v, ((x + w) as f32, y as f32)).is_none());
        }
    }
    #[test]
    fn zoomed_summon_keeps_the_source_visible_but_only_accepts_party_destinations() {
        let mut v = View {
            page: Page::Units,
            mode: 4,
            count: 4,
            stock: Some((7, 8)),
            ready: true,
            unit_zoom: true,
            ..View::default()
        };
        assert_eq!(v.overview_slots(), 12);
        let center = |i| {
            let (x, y, w, h) = compact_slot(v, i);
            ((x + w / 2) as f32, (y + h / 2) as f32)
        };
        assert!(matches!(hit_test(v, center(2)), Some(Intent::Row(2))));
        let source = center(6);
        assert!(hit_test(v, source).is_none());
        v.count = 12;
        assert!(matches!(hit_test(v, source), Some(Intent::Row(6))));
    }
    #[test]
    fn healing_picker_only_confirms_lit_portraits_in_either_density() {
        for zoom in [false, true] {
            let v = View {
                page: Page::Units,
                mode: 2,
                count: 12,
                ready: true,
                swap_sheet: true,
                unit_zoom: zoom,
                group_targets: 0x78f,
                stock: Some((7, 8)),
                ..View::default()
            };
            for i in 0..12 {
                let (x, y, w, h) = party_cell(v, i);
                let p = ((x + w / 2) as f32, (y + h - 2) as f32);
                assert_eq!(
                    matches!(hit_test(v, p), Some(Intent::Confirm)),
                    v.group_targets & (1 << i) != 0
                );
                assert!(
                    matches!(hit_test(View {group_targets:0,..v},p),Some(Intent::Row(row)) if row as usize==i)
                );
            }
            assert!(hit_test(v, (760., 410.)).is_none());
        }
    }
    #[test]
    fn group_cast_selects_the_whole_grid_without_cursor_navigation() {
        let unit = |id| {
            Some(crate::battle::Unit {
                id,
                ..Default::default()
            })
        };
        let roster = vec![
            unit(0),
            unit(81),
            None,
            unit(14),
            unit(14),
            unit(90),
            unit(81),
        ];
        let mask = crate::menu::group_slots(&roster);
        assert_eq!(mask, 0b0101011);
        let mut g = Game::default();
        g.view = View {
            page: Page::Units,
            mode: 2,
            ready: true,
            count: 12,
            group_targets: mask,
            ..View::default()
        };
        let mut nav = Navigation::default();
        assert!(hit_test(g.view, (635., 420.)).is_none());
        assert!(hit_test(g.view, (780., 511.)).is_none());
        assert!(hit_test(g.view, (764., 420.)).is_none());
        let click = hit_test(g.view, (780., 420.)).unwrap();
        assert!(matches!(click, Intent::Confirm));
        assert!(!nav.command(&g, g.view, click, 10));
        g.view.shortcuts = crate::actions::CONFIRM;
        assert!(nav.command(&g, g.view, click, 11));
        let mut input = InputState::default();
        nav.apply(&g, &mut input, 11);
        assert_eq!(input.buttons, Pad::A);
        let before = g.view;
        g.view.unit_zoom = true;
        assert!(!nav.command(&g, before, click, 25));
        assert!(hit_test(g.view, (635., 290.)).is_none());
        assert!(matches!(
            hit_test(g.view, (780., 290.)),
            Some(Intent::Confirm)
        ));
    }
    #[test]
    fn dlc_clicks_require_separate_confirmation_and_stay_local() {
        let mut nav = Navigation::default();
        let mut game = Game::default();
        game.title_notice = Some(3);
        game.view = View {
            page: Page::Offline,
            mode: 3,
            count: 3,
            ready: true,
            ..Default::default()
        };
        for (tick, x, key) in [(1, 640., Pad::X), (15, 480., Pad::A)] {
            let intent = hit_test(game.view, (x, 465.)).unwrap();
            assert!(matches!(intent,Intent::Shortcut(k) if k==key));
            assert!(nav.command(&game, game.view, intent, tick));
            for t in tick..tick + 7 {
                let mut input = InputState::default();
                nav.apply(&game, &mut input, t);
                nav.title_services(&mut game, &mut input);
                assert!(input.buttons.is_empty());
                assert!(game.dlc.confirming);
                game.view.confirming = true;
                game.view.count = 2;
            }
            if key == Pad::X {
                assert!(game.dlc.change.is_none());
            }
        }
        assert_eq!(game.dlc.change, Some(crate::dlc::Change::Remove));
        game.view.confirming = false;
        game.view.count = 1;
        assert!(hit_test(game.view, (360., 465.)).is_none());
        assert!(matches!(
            hit_test(game.view, (640., 465.)),
            Some(Intent::Shortcut(Pad::B))
        ));
    }

    #[test]
    fn title_services_capture_clicks_and_wait_for_release() {
        for row in [3, 4] {
            let mut nav = Navigation::default();
            let mut g = Game::default();
            g.view = View {
                page: Page::Title,
                row,
                ready: true,
                count: 5,
                ..Default::default()
            };
            assert!(nav.command(&g, g.view, Intent::Row(row), 1));
            for tick in 1..=5 {
                let mut input = InputState::default();
                nav.apply(&g, &mut input, tick);
                nav.title_services(&mut g, &mut input);
                assert!(input.buttons.is_empty());
                assert_eq!(g.title_notice, Some(row));
                g.view.page = Page::Offline;
            }
            assert!(hit_test(g.view, (123., 415.)).is_none());
            assert!(matches!(hit_test(g.view, (613., 436.)), Some(Intent::Back)));
            for _ in 0..8 {
                let mut input = InputState {
                    buttons: Pad::A,
                    ..Default::default()
                };
                nav.title_services(&mut g, &mut input);
                assert!(input.buttons.is_empty());
                assert_eq!(g.title_notice, None);
                g.view.page = Page::Title;
            }
            nav.title_services(&mut g, &mut InputState::default());
            g.view.row = 1;
            let mut load = InputState {
                buttons: Pad::A,
                ..Default::default()
            };
            nav.title_services(&mut g, &mut load);
            assert!(load.buttons.contains(Pad::A));
        }
    }
    #[test]
    fn talk_skill_controls_stay_left_of_the_speaker() {
        let mut v = View {
            page: Page::Hidden,
            skill_change: true,
            ready: true,
            choice: Some(0),
            count: 2,
            shortcuts: 0x4a00,
            ..Default::default()
        };
        let (l, t, w, h) = geometry(v);
        assert!(l + w < 570 && t + h * 2 < 540);
        for i in 0..2 {
            assert!(
                matches!(hit_test(v, ((l+50) as f32,(t+i*h+25) as f32)), Some(Intent::Row(n)) if i==i32::from(n))
            );
        }
        for (x, y, _, _) in prompt_keys(v) {
            assert!(x > 0 && x + 130 < 570 && y > 215 && y + 46 < t);
            assert!(hit_test(v, ((x + 50) as f32, (y + 20) as f32)).is_some());
        }
        v.page = Page::Dialogue;
        v.choice = None;
        v.mode = 0x85;
        v.count = 3;
        let (x, y) = crate::dialogue::origin(v);
        for i in 0..3 {
            let px = x + crate::dialogue::width(v.mode) * i + 42;
            assert!(px < 570);
            assert!(
                matches!(hit_test(v,(px as f32,(y+18) as f32)),Some(Intent::Row(n)) if i==i32::from(n))
            );
        }
    }

    #[test]
    fn revival_choice_keeps_the_live_next_key() {
        let mut game = Game::default();
        game.view = View {
            page: Page::Hidden,
            choice: Some(0),
            count: 2,
            ready: true,
            shortcuts: 0x2800,
            ..Default::default()
        };
        let view = game.view;
        let keys: Vec<_> = prompt_keys(view).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].2, Pad::R);
        let (x, y, key, label) = keys[1];
        assert_eq!((key, label), (Pad::A, crate::i18n::NEXT));
        let point = ((x + 65) as f32, (y + 23) as f32);
        let intent = hit_test(view, point).unwrap();
        let mut nav = Navigation::default();
        assert!(nav.command(&game, view, intent, 10));
        let mut input = InputState::default();
        nav.apply(&game, &mut input, 10);
        assert_eq!(input.buttons, Pad::A);
        game.view.ready = false;
        assert!(hit_test(game.view, point).is_none());
        assert!(prompt_keys(game.view).all(|(_, _, key, _)| key != Pad::A));
    }

    #[test]
    fn partner_and_transaction_prompts_route_live_buttons_around_the_answers() {
        for (page, mode) in [
            (Page::List, crate::camp::PARTNER),
            (Page::Save, 11),
            (Page::List, crate::shop::APPRAISE + 2),
        ] {
            let mut g = Game::default();
            g.view = View {
                page,
                mode,
                ready: true,
                count: 2,
                choice: Some(0),
                shortcuts: 0x4a00,
                ..View::default()
            };
            let v = g.view;
            assert!(v.prompt_controls());
            let (l, t, w, h) = geometry(v);
            let keys: Vec<_> = prompt_keys(v).collect();
            let expected: &[Pad] = if partner_prompt(v) {
                &[Pad::B]
            } else {
                &[Pad::R, Pad::B, Pad::A]
            };
            assert_eq!(keys.len(), expected.len());
            for ((x, y, key, _), &expected) in keys.into_iter().zip(expected) {
                assert_eq!(key, expected);
                if partner_prompt(v) {
                    assert!(x >= 0 && (x + 130 < l || x > l + 2 * w) && x + 130 < 1120);
                    assert!(y >= t && y + 46 <= t + h);
                } else {
                    if page == Page::Save && mode == 11 {
                        assert!(
                            y + 46 < t
                                && t >= 540
                                && t + 2 * h <= 660
                                && l >= 740
                                && hit_test(v, (1000., 260.)).is_none()
                        );
                    } else {
                        assert!(y > t + 2 * h && y + 46 <= 510);
                    }
                }
                for (dx, dy) in [(0, 0), (129, 45)] {
                    let intent = hit_test(v, ((x + dx) as f32, (y + dy) as f32)).unwrap();
                    let mut nav = Navigation::default();
                    assert!(nav.command(&g, v, intent, 10));
                    let mut input = InputState::default();
                    nav.apply(&g, &mut input, 10);
                    assert_eq!(input.buttons, expected);
                }
            }
            if partner_prompt(v) {
                assert!(l >= PARTNER_LEFT && l + 2 * w <= PARTNER_LEFT + PARTNER_WIDTH);
                assert!(t >= 280 && t + h <= PARTNER_HELP);
                for i in 0..2 {
                    let hit = hit_test(v, ((l + i * w + w / 2) as f32, (t + h / 2) as f32));
                    assert!(matches!(hit, Some(Intent::Row(r)) if i == i32::from(r)));
                }
                assert!(hit_test(v, (1160., 680.)).is_none());
                let inline = hit_test(v, ((l + w - 50) as f32, (t + 20) as f32)).unwrap();
                let mut nav = Navigation::default();
                assert!(nav.command(&g, v, inline, 14));
                let mut input = InputState::default();
                nav.apply(&g, &mut input, 14);
                assert_eq!(input.buttons, Pad::A);
            }
            g.view.shortcuts = 0;
            assert!(prompt_keys(g.view).next().is_none());
            g.view.choice = None;
            assert!(!g.view.prompt_controls());
        }
    }

    #[test]
    fn room_roster_keeps_actions_and_pointer_targets_above_the_actors() {
        let v = View {
            speakers: true,
            choice: Some(0),
            count: 3,
            shortcuts: 0xa20,
            ready: true,
            ..Default::default()
        };
        let (x, y, w, h) = geometry(v);
        assert!(y + 3 * h < 330);
        for i in 0..3 {
            let p = ((x + w - 30) as f32, (y + i * h + h / 2) as f32);
            assert!(matches!(hit_test(v, p), Some(Intent::Row(r)) if i == i32::from(r)));
        }
        let keys: Vec<_> = prompt_keys(v).collect();
        assert_eq!(keys.len(), 3);
        for (l, t, _, _) in keys {
            assert!(l >= 0 && t > 0 && t + 46 < y);
            assert!(hit_test(v, ((l + 60) as f32, (t + 20) as f32)).is_some());
        }
    }

    #[test]
    fn queued_answers_accept_only_the_live_message_buttons() {
        for (page, mode) in [
            (Page::List, crate::camp::PARTNER),
            (Page::List, crate::fusion::BOOK),
            (Page::Stats, 0),
            (Page::List, crate::results::REPLACE),
            (Page::Whisper, 100),
        ] {
            let mut g = Game::default();
            g.view = View {
                page,
                mode,
                choice: Some(0),
                count: 2,
                shortcuts: 0x4a00,
                ..View::default()
            };
            let v = g.view;
            let (x, y, w, h) = geometry(v);
            let row = ((x + w / 2) as f32, (y + h / 2) as f32);
            assert!(hit_test(v, row).is_none());
            let mut nav = Navigation::default();
            assert!(!nav.command(&g, v, Intent::Row(0), 0));
            assert!(!nav.command(&g, v, Intent::Shortcut(Pad::X), 0));
            let keys: Vec<_> = if v.prompt_controls() {
                prompt_keys(v).collect()
            } else {
                replacement_keys(v).collect()
            };
            assert_eq!(keys.len(), 3);
            for (x, y, key, _) in keys {
                let hit = hit_test(v, ((x + 50) as f32, (y + 20) as f32)).unwrap();
                let mut nav = Navigation::default();
                assert!(nav.command(&g, v, hit, 10));
                let mut input = InputState::default();
                nav.apply(&g, &mut input, 10);
                assert_eq!(input.buttons, key);
            }
            g.view.shortcuts = 0;
            assert!(!nav.command(&g, g.view, Intent::Confirm, 11));
            g.view = View {
                ready: true,
                epoch: v.epoch + 1,
                ..v
            };
            assert!(!nav.command(&g, v, Intent::Confirm, 12));
            assert!(matches!(hit_test(g.view, row), Some(Intent::Row(0))));
        }
    }
    #[test]
    fn stat_confirmation_preserves_all_three_controls_below_the_choices() {
        let v = View {
            page: Page::Stats,
            choice: Some(0),
            count: 2,
            shortcuts: 0x4a00,
            ready: true,
            ..Default::default()
        };
        let (l, t, _, h) = geometry(v);
        assert!(t > 300);
        for i in 0..2 {
            let hit = hit_test(v, ((l + 80) as f32, (t + i * h + 30) as f32));
            assert!(matches!(hit, Some(Intent::Row(r)) if i == i32::from(r)));
        }
        let keys: Vec<_> = prompt_keys(v).collect();
        assert_eq!(keys.len(), 3);
        for ((x, y, key, _), expected) in keys.into_iter().zip([Pad::R, Pad::B, Pad::A]) {
            assert_eq!(key, expected);
            assert!(y > t + 2 * h && y + 46 < 550);
            let hit = hit_test(v, ((x + 60) as f32, (y + 20) as f32));
            if key == Pad::A {
                assert!(matches!(hit, Some(Intent::Confirm)));
            } else {
                assert!(matches!(hit, Some(Intent::Shortcut(k)) if k == key));
            }
        }
    }
    #[test]
    fn facility_prompts_offer_only_the_enabled_actions() {
        let mut v = View {
            page: Page::Hidden,
            ready: true,
            count: 4,
            choice: Some(1),
            shortcuts: (1 << 11) | (1 << 5) | (1 << 9),
            ..Default::default()
        };
        assert!(matches!(
            hit_test(v, (856., 188.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(
            hit_test(v, (998., 188.)),
            Some(Intent::Shortcut(Pad::B))
        ));
        assert!(matches!(hit_test(v, (1157., 188.)), Some(Intent::Confirm)));
        v.shortcuts = 1 << 9;
        assert!(hit_test(v, (998., 188.)).is_none());
        assert!(matches!(hit_test(v, (1120., 272.)), Some(Intent::Row(0))));
    }
    #[test]
    fn demon_level_rows_track_the_short_and_full_skill_lists() {
        for count in 1..=8 {
            let v = View {
                page: Page::Level,
                count,
                ready: true,
                ..Default::default()
            };
            let (x, y, w, h) = geometry(v);
            assert!(x >= 960 && x + w + 11 <= 1280);
            assert!(y >= 140 && y + h * i32::from(count) + 135 + 27 <= 540);
            for i in 0..count {
                let point = ((x + w / 2) as f32, (y + h * i32::from(i) + h / 2) as f32);
                assert!(matches!(hit_test(v, point), Some(Intent::Row(r)) if r == i));
            }
        }
    }
    #[test]
    fn level_rows_do_not_advance_the_message() {
        let mut game = Game::default();
        game.view = View {
            page: Page::Level,
            mode: 15,
            count: 2,
            partner_level: true,
            ready: true,
            ..Default::default()
        };
        let v = game.view;
        assert!(matches!(hit_test(v, (100., 340.)), Some(Intent::Row(1))));
        assert!(matches!(
            hit_test(v, (1170., 22.)),
            Some(Intent::Shortcut(Pad::A))
        ));
        assert!(!Navigation::default().command(&game, v, Intent::Row(0), 4));
        assert!(hit_test(v, (1104., 662.)).is_none());
    }
    #[test]
    fn difficulty_header_only_accepts_input_while_selecting() {
        let mut v = View {
            page: Page::Difficulty,
            ready: true,
            count: 3,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (675., 190.)), Some(Intent::Back)));
        assert!(matches!(hit_test(v, (815., 190.)), Some(Intent::Confirm)));
        v.ready = false;
        assert!(hit_test(v, (815., 190.)).is_none());
        v.ready = true;
        v.choice = Some(0);
        v.count = 2;
        assert!(hit_test(v, (815., 190.)).is_none());
    }
    #[test]
    fn effects_shortcuts_leave_the_party_rows_clear() {
        let view = View {
            page: Page::Battle,
            mode: 2,
            ready: true,
            shortcuts: 1 | (1 << 5),
            ..View::default()
        };
        assert!(matches!(
            hit_test(view, (550., 390.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(
            hit_test(view, (700., 390.)),
            Some(Intent::Shortcut(Pad::B))
        ));
        assert!(hit_test(view, (700., 690.)).is_none());
    }
    #[test]
    fn story_replies_clear_the_face_and_subtitles() {
        let v = View {
            page: Page::Hidden,
            ready: true,
            count: 3,
            choice: Some(0),
            shortcuts: (1 << 11) | (1 << 9),
            ..View::default()
        };
        assert!(hit_test(v, (988., 263.)).is_none());
        for i in 0..3 {
            assert!(
                matches!(hit_test(v,(977.,376.+50.*i as f32)), Some(Intent::Row(row)) if row==i)
            );
        }
        assert!(hit_test(v, (718., 470.)).is_none());
        assert!(matches!(hit_test(v, (1170., 520.)), Some(Intent::Confirm)));
        assert!(matches!(
            hit_test(v, (983., 520.)),
            Some(Intent::Shortcut(Pad::R))
        ));
    }
    #[test]
    fn cathedral_messages_keep_next_stationary_when_auto_drops_out() {
        for (mode, count) in [(15, 4), (14, 3)] {
            let view = View {
                page: Page::Dialogue,
                mode,
                count,
                ready: true,
                mido_line: true,
                ..View::default()
            };
            assert!(matches!(hit_test(view,(570.,30.)), Some(Intent::Row(i)) if i==count-1));
            assert!(hit_test(view, (1175., 30.)).is_none());
            assert_eq!(hit_test(view, (102., 30.)).is_some(), mode == 15);
        }
    }
    #[test]
    fn priced_dialogue_keeps_clicks_clear_of_the_total() {
        let view = View {
            page: Page::Dialogue,
            mode: 15,
            count: 4,
            ready: true,
            price_visible: true,
            ..View::default()
        };
        assert!(matches!(hit_test(view, (735., 90.)), Some(Intent::Row(3))));
        assert!(hit_test(view, (1175., 30.)).is_none());
        assert!(hit_test(view, (930., 90.)).is_none());
    }
    #[test]
    fn completing_a_file_action_drops_the_slot_hitboxes_and_mouse_pulse() {
        let mut g = Game::default();
        g.view = View {
            page: Page::Dialogue,
            mode: 15,
            count: 4,
            ready: true,
            ..View::default()
        };
        assert!(hit_test(g.view, (1090., 689.)).is_none());
        let next = hit_test(g.view, (1175., 30.)).unwrap();
        let mut nav = Navigation::default();
        assert!(nav.command(&g, g.view, next, 1));
        let mut input = InputState::default();
        nav.apply(&g, &mut input, 1);
        assert_eq!(input.buttons, Pad::A);
        g.view = View {
            page: Page::Save,
            epoch: 1,
            ready: true,
            count: 5,
            ..View::default()
        };
        let mut input = InputState::default();
        nav.apply(&g, &mut input, 2);
        assert!(input.buttons.is_empty());
    }
    #[test]
    fn quest_completion_click_advances_without_fast_forwarding() {
        let mut game = Game::default();
        game.view = View {
            page: Page::Dialogue,
            mode: 8,
            count: 1,
            ready: true,
            ..View::default()
        };
        assert!(hit_test(game.view, (989., 685.)).is_none());
        let next = hit_test(game.view, (1180., 685.)).unwrap();
        let mut nav = Navigation::default();
        assert!(nav.command(&game, game.view, next, 1));
        let mut input = InputState::default();
        nav.apply(&game, &mut input, 1);
        assert_eq!(input.buttons, Pad::A);
    }
    #[test]
    fn mikado_uses_the_raised_row_and_district_specific_actions() {
        let mut v = View {
            page: Page::List,
            mode: crate::inventory::MIKADO,
            count: 7,
            row: 2,
            ready: true,
            shortcuts: crate::actions::CONFIRM,
            ..View::default()
        };
        let (x, y, _, h) = geometry(v);
        for (left, top) in [(x - 17, y + h * 2 - 2), (x + 15, y + h * 3 + 2)] {
            assert!(matches!(
                hit_test(v, (left as f32, top as f32)),
                Some(Intent::Row(2))
            ));
        }
        assert!(matches!(
            hit_test(v, (1000., (y + h * 3 + 5) as f32)),
            Some(Intent::Row(3))
        ));
        assert!(hit_test(v, (970., 679.)).is_none());
        assert!(matches!(
            hit_test(v, (820., 679.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        assert!(matches!(hit_test(v, (1180., 679.)), Some(Intent::Confirm)));
        v.shortcuts |= 1 << 5;
        assert!(matches!(hit_test(v, (970., 679.)), Some(Intent::Back)));
        v.ready = false;
        assert!(hit_test(v, (1180., 679.)).is_none());
    }

    #[test]
    fn terminal_lists_keep_help_above_the_system_voice_subtitle() {
        for count in 1..=10 {
            let v = View {
                page: Page::List,
                mode: crate::inventory::TERMINAL,
                count,
                ready: true,
                ..View::default()
            };
            let (_, y, _, h) = geometry(v);
            let end = y + i32::from(count) * h;
            assert!(y - 61 >= 10 && end + 22 + 79 < 510);
            for row in 0..count {
                let mid = y + i32::from(row) * h + h / 2;
                assert!(matches!(
                    hit_test(v, (968., mid as f32)), Some(Intent::Row(i)) if i == row
                ));
            }
            assert!(
                matches!(hit_test(v, (968., (end - 10) as f32)),Some(Intent::Row(row)) if row+1 == count)
            );
            assert!(hit_test(v, (968., (end + 31) as f32)).is_none());
        }
    }
    #[test]
    fn terminal_clicks_follow_visible_rows_and_require_a_second_click_to_travel() {
        let mut game = Game::default();
        game.view = View {
            page: Page::List,
            mode: crate::inventory::TERMINAL,
            ready: true,
            count: 3,
            row: 0,
            ..View::default()
        };
        let mut nav = Navigation::default();
        let row = hit_test(game.view, (986., 266.)).unwrap();
        assert!(matches!(row, Intent::Row(2)));
        assert!(nav.command(&game, game.view, row, 1));
        for (tick, index, key) in [(1, 0, Pad::DOWN), (15, 1, Pad::DOWN), (29, 2, Pad::empty())] {
            game.view.row = index;
            let mut input = InputState::default();
            nav.apply(&game, &mut input, tick);
            assert_eq!(input.buttons, key);
        }
        assert!(hit_test(game.view, (986., 308.)).is_none());
        let row = hit_test(game.view, (986., 266.)).unwrap();
        assert!(nav.command(&game, game.view, row, 30));
        let mut input = InputState::default();
        nav.apply(&game, &mut input, 30);
        assert_eq!(input.buttons, Pad::A);
        assert!(matches!(
            hit_test(game.view, (970., 678.)),
            Some(Intent::Back)
        ));
    }
    #[test]
    fn quest_and_story_actions_follow_their_visible_bounds() {
        let mut v = View {
            page: Page::Dialogue,
            mode: 24,
            count: 2,
            ready: true,
            ..Default::default()
        };
        assert!(hit_test(v, (988., 26.)).is_none());
        assert!(matches!(hit_test(v, (988., 685.)), Some(Intent::Row(0))));
        v.page = Page::Hidden;
        v.choice = Some(0);
        assert!(hit_test(v, (980., 255.)).is_none());
        assert!(matches!(hit_test(v, (980., 401.)), Some(Intent::Row(0))));
        assert!(matches!(hit_test(v, (980., 465.)), Some(Intent::Row(1))));
    }
    #[test]
    fn item_rail_wrap_and_raised_row_have_distinct_hit_regions() {
        let mut v = View {
            page: Page::Battle,
            mode: 10,
            count: 6,
            row: 5,
            ready: true,
            item_scroll: true,
            shortcuts: 0x227,
            ..View::default()
        };
        let (l, t, w, h) = geometry(v);
        let hit = |v, x: i32, y: i32| hit_test(v, (x as f32, y as f32));
        assert!(matches!(
            hit(v, l + w + 12, t + 6),
            Some(Intent::Shortcut(Pad::UP))
        ));
        assert!(matches!(
            hit(v, l + w + 12, t + 6 * h - 6),
            Some(Intent::Shortcut(Pad::DOWN))
        ));
        assert!(matches!(
            hit(v, l - 16, t + 5 * h - 2),
            Some(Intent::Row(5))
        ));
        assert!(matches!(
            hit(v, l + 12, t + 5 * h - 4),
            Some(Intent::Row(4))
        ));
        v.row = 0;
        assert!(matches!(hit(v, l + 4, t + h + 2), Some(Intent::Row(0))));
        assert!(matches!(hit(v, l + 4, t + h + 3), Some(Intent::Row(1))));
        v.item_scroll = false;
        assert!(hit(v, l + w + 12, t + 6).is_none());
    }
    #[test]
    fn inbox_fourth_letter_and_scroll_buttons_have_distinct_targets() {
        let mut v = View {
            page: Page::List,
            mode: crate::database::INBOX,
            count: 4,
            row: 2,
            item_scroll: true,
            ready: true,
            ..Default::default()
        };
        let (x, y, w, h) = geometry(v);
        let arrow = |v, dy: i32| hit_test(v, ((x + w + 12) as f32, (y + dy) as f32));
        assert!(matches!(
            hit_test(v, ((x + 80) as f32, (y + 3 * h + 28) as f32)),
            Some(Intent::Row(3))
        ));
        assert!(matches!(arrow(v, 7), Some(Intent::Shortcut(Pad::UP))));
        assert!(matches!(
            arrow(v, 4 * h - 7),
            Some(Intent::Shortcut(Pad::DOWN))
        ));
        v.item_scroll = false;
        v.count = 3;
        assert!(arrow(v, 7).is_none());
    }
    #[test]
    fn short_skill_lists_leave_horizontal_input_to_the_command_strip() {
        let mut game = Game::default();
        let mut nav = Navigation::default();
        for count in 1..=3 {
            game.view = View {
                page: Page::Battle,
                mode: 8,
                count,
                ready: true,
                shortcuts: 0x225,
                ..Default::default()
            };
            for buttons in [Pad::RIGHT, Pad::LEFT, Pad::A, Pad::B] {
                let mut input = InputState {
                    buttons,
                    ..Default::default()
                };
                nav.apply(&game, &mut input, 1);
                assert_eq!(input.buttons, buttons);
                assert!(nav.target.is_none());
            }
        }
        let bridge = View {
            mode: 9,
            count: 0,
            opening_skills: true,
            ..game.view
        };
        for p in [(985., 610.), (120., 91.), (72., 542.), (660., 538.)] {
            assert!(hit_test(bridge, p).is_none());
        }
    }
    #[test]
    fn turn_and_next_return_to_commands_without_cancelling_manual_skill() {
        for trigger in [17, 23] {
            let mut game = Game::default();
            game.view = View {
                page: Page::Battle,
                ready: true,
                count: 7,
                ..Default::default()
            };
            let mut nav = Navigation::default();
            for (tick, mode) in [trigger, 9, 8, 1, 9, 8].into_iter().enumerate() {
                game.view.mode = mode;
                let mut input = InputState::default();
                nav.apply(&game, &mut input, tick as u64);
                assert_eq!(input.buttons.contains(Pad::B), tick == 2);
                assert_eq!(nav.hold_grid(game.view), tick == 2);
            }
        }
    }
    #[test]
    fn skill_page_arrows_never_confirm_the_current_row() {
        let mut v = View {
            page: Page::Battle,
            mode: 8,
            ready: true,
            count: 7,
            ..Default::default()
        };
        assert!(skill_hit(v, 1257., 594.).is_none());
        assert!(matches!(skill_hit(v, 1257., 692.), Some(Intent::Row(6))));
        v.skill_start = 6;
        v.row = 6;
        assert!(matches!(skill_hit(v, 1257., 594.), Some(Intent::Row(0))));
        assert!(skill_hit(v, 1257., 692.).is_none());
    }
    #[test]
    fn skill_grid_skips_intermediate_commands_and_clamps_the_tail() {
        for n in 4..=12 {
            for i in 0..n {
                for dir in [-2, -1, 1, 2] {
                    let dest = grid_neighbor(i, n, 2, dir);
                    assert!(dest < n);
                    if dir.abs() == 1 {
                        assert_eq!(i / 2, dest / 2);
                    }
                }
            }
        }
        assert_eq!(grid_neighbor(5, 7, 2, 2), 6);
        assert_eq!(grid_neighbor(6, 7, 2, 1), 6);
        assert_eq!(grid_neighbor(6, 7, 2, -2), 4);
        let mut g = Game::default();
        g.view = View {
            page: Page::Battle,
            mode: 8,
            count: 7,
            row: 2,
            ready: true,
            ..Default::default()
        };
        let mut nav = Navigation::default();
        let mut input = InputState {
            buttons: Pad::DOWN,
            ..Default::default()
        };
        nav.apply(&g, &mut input, 10);
        assert_eq!(input.buttons, Pad::DOWN);
        assert_eq!(nav.target, Some((0, 4)));
        g.view.row = 3;
        input.buttons = Pad::DOWN | Pad::A;
        nav.apply(&g, &mut input, 14);
        assert_eq!(input.buttons, Pad::DOWN);
        input.buttons = Pad::B;
        nav.apply(&g, &mut input, 15);
        assert_eq!(nav.target, None);
        assert_eq!(input.buttons, Pad::B);
    }
    #[test]
    fn bottom_targets_follow_the_mask_and_leave_the_old_strip_inactive() {
        let mut v = View {
            page: Page::Battle,
            mode: 19,
            count: 5,
            row: 2,
            ready: true,
            target_strip: true,
            ..Default::default()
        };
        let (x, y, w, _) = geometry(v);
        let hit = |v, i: i32, dy: i32| hit_test(v, ((x + w * i + 12) as f32, (y + dy) as f32));
        for i in 0..5 {
            assert!(matches!(hit(v,i,20),Some(Intent::Row(k)) if k==i as u8));
        }
        assert!(matches!(hit(v, 2, -4), Some(Intent::Row(2))));
        assert!(hit_test(v, (500., 70.)).is_none());
        v.shortcuts = 0x220;
        assert!(hit_test(v, (62., 575.)).is_none());
        assert!(matches!(hit_test(v, (630., 32.)), Some(Intent::Confirm)));
        v.group_targets = 0b10001;
        assert!(matches!(hit(v, 0, 6), Some(Intent::Confirm)));
        assert!(matches!(hit(v, 4, 6), Some(Intent::Confirm)));
        assert!(hit(v, 2, 6).is_none());
    }
    #[test]
    fn all_battle_commands_remain_clickable_after_scrolling() {
        for count in 7..=10 {
            for start in 0..=count - 6 {
                for selected in start..start + 6 {
                    let view = View {
                        page: Page::Battle,
                        mode: 8,
                        count,
                        row: selected,
                        skill_start: start,
                        ready: true,
                        shortcuts: 0x227,
                        ..Default::default()
                    };
                    for n in 0..6 {
                        let (x, y, w, h) = skill_cell(view, n);
                        let point = ((x + w / 2) as f32, (y + h / 2) as f32);
                        assert!(
                            matches!(hit_test(view,point), Some(Intent::Row(index)) if index==start+n)
                        );
                    }
                    let (x, sy, _, _) = skill_cell(view, selected - start);
                    assert!(
                        matches!(hit_test(view,((x-15)as f32,(sy-4)as f32)),Some(Intent::Row(index)) if index==selected)
                    );
                    assert!(hit_test(view, ((x + 10) as f32, 710.)).is_none());
                }
            }
        }
    }
    #[test]
    fn raised_row_owns_its_border_even_over_a_neighbour() {
        for (page, mode) in [
            (Page::List, crate::fusion::SEARCH),
            (Page::List, crate::status::DEMON),
            (Page::List, 2),
            (Page::Whisper, 3),
            (Page::Whisper, 4),
        ] {
            let v = View {
                page,
                row: 2,
                count: 5,
                ready: true,
                mode,
                ..Default::default()
            };
            let (l, t, _, h) = geometry(v);
            for point in [
                (l - 11, t + 2 * h),
                (l + 4, t + 2 * h - 2),
                (l + 4, t + 3 * h + 1),
            ] {
                assert!(matches!(
                    hit_test(v, (point.0 as f32, point.1 as f32)),
                    Some(Intent::Row(2))
                ));
            }
            assert!(matches!(
                hit_test(v, ((l + 5) as f32, (t + 3 * h + 5) as f32)),
                Some(Intent::Row(3))
            ));
        }
    }
    #[test]
    fn horizontal_command_rail_has_no_hidden_rows() {
        for count in [3, 4, 5, 6, 7, 8] {
            let view = View {
                page: Page::Battle,
                mode: 1,
                count,
                ready: true,
                shortcuts: 0x227,
                ..Default::default()
            };
            let (x, y, w, h) = geometry(view);
            assert!(x >= 730 && x + w * i32::from(count) == 1262);
            assert!(y - 13 > crate::actions::command_keys_y(view) + 47);
            assert!(!matches!(
                hit_test(view, (294., 468.)),
                Some(Intent::Row(_))
            ));
            for i in 0..i32::from(count) {
                assert!(
                    matches!(hit_test(view,((x+w*i+8)as f32,(y+8)as f32)),Some(Intent::Row(n))if i==n as i32)
                );
            }
            assert!(hit_test(view, ((x + 7) as f32, (y + h + 10) as f32)).is_none());
            assert!(hit_test(view, (1155., 673.)).is_none());
            assert!(hit_test(view, (727., 475.)).is_none());
            assert!(matches!(
                hit_test(view, (555., 520.)),
                Some(Intent::Confirm)
            ));
            assert!(matches!(hit_test(view, (435., 520.)), Some(Intent::Back)));
            for edge in [x - 1, x + w * i32::from(count)] {
                assert!(!matches!(
                    hit_test(view, (edge as f32, (y + 8) as f32)),
                    Some(Intent::Row(_))
                ));
            }
        }
    }
    #[test]
    fn scout_advances_and_selects_without_covering_the_speaker() {
        let mut v = View {
            page: Page::Battle,
            mode: 29,
            ready: true,
            shortcuts: 0x3c00,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (1170., 670.)), Some(Intent::Confirm)));
        assert!(matches!(
            hit_test(v, (710., 670.)),
            Some(Intent::Shortcut(Pad::L))
        ));
        assert!(hit_test(v, (1170., 30.)).is_none());
        v.choice = Some(0);
        v.count = 2;
        v.shortcuts = 1 << 11 | 1 << 9;
        assert!(hit_test(v, (710., 30.)).is_none());
        assert!(matches!(
            hit_test(v, (1060., 518.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(hit_test(v, (1050., 460.)), Some(Intent::Row(1))));
        v.count = 3;
        assert!(hit_test(v, (1050., 314.)).is_none());
        for i in 0..3 {
            assert!(
                matches!(hit_test(v,(1050.,377.+f32::from(i)*50.)),Some(Intent::Row(n)) if i==n)
            );
        }
    }
    #[test]
    fn fusion_result_layout_switches_and_materials_are_read_only() {
        use crate::fusion::{COMPACT, RECIPE};
        let mut v = View {
            page: Page::List,
            mode: 108,
            count: 2,
            ready: true,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (398., 225.)), Some(Intent::Row(1))));
        assert!(matches!(
            hit_test(v, (307., 670.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        v.mode = COMPACT;
        v.count = 10;
        assert!(matches!(hit_test(v, (210., 400.)), Some(Intent::Row(9))));
        assert!(matches!(
            hit_test(v, (431., 670.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        v.mode = RECIPE;
        v.count = 4;
        assert!(hit_test(v, (767., 291.)).is_none());
        assert!(matches!(
            hit_test(v, (130., 675.)),
            Some(Intent::Shortcut(Pad::L))
        ));
        assert!(matches!(
            hit_test(v, (283., 675.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(hit_test(v, (1123., 670.)), Some(Intent::Confirm)));
        v.ready = false;
        assert!(hit_test(v, (1123., 670.)).is_none());
    }
    #[test]
    fn battle_fusion_keeps_clicks_away_from_the_placement_instructions() {
        let mut v = View {
            page: Page::Units,
            mode: crate::fusion::combat::PLACE,
            ready: true,
            count: 12,
            shortcuts: 0x2a0,
            ..Default::default()
        };
        assert!(hit_test(v, (1100., 675.)).is_none());
        let buttons: Vec<_> = crate::actions::actions(v).collect();
        assert_eq!(buttons.len(), 3);
        for (x, y, key, _) in buttons {
            assert!(y < 60);
            let intent = hit_test(v, ((x + 10) as f32, (y + 12) as f32));
            if key == Pad::A {
                assert!(matches!(intent, Some(Intent::Confirm)));
            } else {
                assert!(matches!(intent, Some(Intent::Shortcut(k)) if k == key));
            }
        }
        v.page = Page::List;
        v.mode = crate::fusion::combat::SKILLS;
        let back = crate::database::actions_left(v.mode) + 2 * 155 + 40;
        assert!(matches!(
            hit_test(v, (back as f32, 687.)),
            Some(Intent::Back)
        ));
    }

    #[test]
    fn skill_controls_follow_the_context_of_the_open_tab() {
        let mut v = View {
            page: Page::List,
            mode: crate::status::QUICK,
            ready: true,
            count: 4,
            ..Default::default()
        };
        let order = crate::database::actions_left(v.mode) + 2 * 155 + 40;
        assert!(matches!(
            hit_test(v, (order as f32, 687.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        v.mode = crate::fusion::PREVIEW;
        let change = crate::database::actions_left(v.mode) + 2 * 155 + 40;
        assert!(matches!(
            hit_test(v, (change as f32, 687.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        v.mode = crate::fusion::BIO;
        assert!(hit_test(v, (216., 193.)).is_none());
        v.mode = crate::fusion::SEARCH;
        assert!(matches!(
            hit_test(v, (115., 490.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        assert!(matches!(
            hit_test(v, (315., 480.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        v.mode = crate::fusion::OPTIONS;
        assert!(hit_test(v, (315., 480.)).is_none());
        assert!(hit_test(v, (1150., 668.)).is_none());
        assert!(matches!(hit_test(v, (1150., 485.)), Some(Intent::Confirm)));
    }
    #[test]
    fn journal_obeys_live_tab_and_sort_permissions() {
        let mut v = View {
            page: Page::List,
            mode: crate::journal::MODE,
            shortcuts: 27,
            count: 4,
            ready: true,
            ..Default::default()
        };
        for (x, y, key) in [
            (35., 695., Pad::L),
            (35., 655., Pad::L),
            (211., 684., Pad::R),
            (278., 682., Pad::X),
        ] {
            assert!(matches!(hit_test(v,(x,y)),Some(Intent::Shortcut(k)) if k==key));
            assert!(hit_test(View { shortcuts: 16, ..v }, (x, y)).is_none());
        }
        assert!(hit_test(v, (78., 650.)).is_none());
        v.shortcuts = 16;
        assert!(matches!(hit_test(v, (358., 690.)), Some(Intent::Back)));
        assert!(hit_test(v, (720., 684.)).is_none());
        v.count = 10;
        let (l, t, w, h) = geometry(v);
        for row in 0..10 {
            let y = (t + row * h + h / 2) as f32;
            for x in [l + 1, l + w - 1] {
                assert!(
                    matches!(hit_test(v, (x as f32, y)), Some(Intent::Row(i)) if i32::from(i)==row)
                );
            }
            assert!(hit_test(v, (crate::journal::LEFT as f32, y)).is_none());
        }
    }
    #[test]
    fn target_tiles_follow_enemy_order_and_leave_the_scene_clear() {
        let mut view = View {
            page: Page::Battle,
            mode: 19,
            ready: true,
            ..Default::default()
        };
        for count in 1..=12 {
            view.count = count;
            let (x, y, w, h) = geometry(view);
            for i in 0..count {
                let point = ((x + w * i32::from(i) + w / 2) as f32, (y + h / 2) as f32);
                assert!(matches!(hit_test(view,point),Some(Intent::Row(row)) if row==i));
            }
            assert!(hit_test(view, (360., 130.)).is_none());
            assert!(hit_test(view, (940., 56.)).is_none());
            view.shortcuts = (1 << 5) | (1 << 9);
            assert!(matches!(
                hit_test(view, (80., 579.)),
                Some(Intent::Shortcut(Pad::B))
            ));
            assert!(matches!(
                hit_test(view, (210., 579.)),
                Some(Intent::Confirm)
            ));
        }
    }
    #[test]
    fn multi_enemy_tiles_confirm_the_whole_selection_without_moving_a_cursor() {
        let mut game = Game::default();
        game.view = View {
            page: Page::Battle,
            mode: 19,
            ready: true,
            count: 4,
            group_targets: 0b1111,
            ..View::default()
        };
        let (x, y, w, h) = geometry(game.view);
        let point = |i| ((x + w * i + w / 2) as f32, (y + h / 2) as f32);
        for i in 0..4 {
            let click = hit_test(game.view, point(i)).unwrap();
            assert!(matches!(click, Intent::Confirm));
            let mut nav = Navigation::default();
            assert!(!nav.command(&game, game.view, click, 10));
            game.view.shortcuts = crate::actions::CONFIRM;
            assert!(nav.command(&game, game.view, click, 11));
            let mut input = InputState::default();
            nav.apply(&game, &mut input, 11);
            assert_eq!(input.buttons, Pad::A);
            game.view.shortcuts = 0;
        }
        let before = game.view;
        game.view.group_targets = 0b1011;
        game.view.shortcuts = crate::actions::CONFIRM;
        assert!(hit_test(game.view, point(2)).is_none());
        assert!(!Navigation::default().command(&game, before, Intent::Confirm, 33));
    }
    #[test]
    fn analysis_rows_stay_above_help_and_clear_the_enemy_face() {
        let mut view = View {
            page: Page::Battle,
            mode: 6,
            ready: true,
            ..Default::default()
        };
        for count in 1..=12 {
            view.count = count;
            let (x, y, w, h) = geometry(view);
            assert!(y >= 47 && x > 620 && x + w <= 1260);
            assert_eq!(y + h * i32::from(count), 532);
            assert!(matches!(hit_test(view,(800.,510.)),Some(Intent::Row(i)) if i==count-1));
            assert!(hit_test(view, (800., 565.)).is_none());
            if count <= 4 {
                assert!(hit_test(view, (810., 150.)).is_none());
            }
        }
        view.page = Page::List;
        view.count = 0;
        for mode in [crate::database::SKILLS, crate::database::PROFILE] {
            view.mode = mode;
            assert!(hit_test(view, (812., 510.)).is_none());
            assert!(matches!(
                hit_test(view, (460., 681.)),
                Some(Intent::Shortcut(Pad::L))
            ));
            assert!(matches!(
                hit_test(view, (638., 681.)),
                Some(Intent::Shortcut(Pad::R))
            ));
            assert!(matches!(hit_test(view, (826., 681.)), Some(Intent::Back)));
        }
    }
    #[test]
    fn battle_shortcuts_respect_auto_and_analyze_availability() {
        let mut view = View {
            page: Page::Battle,
            mode: 30,
            ready: true,
            shortcuts: 1,
            ..Default::default()
        };
        assert!(matches!(
            hit_test(view, (105., 545.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        view.shortcuts = 32;
        assert!(matches!(
            hit_test(view, (105., 545.)),
            Some(Intent::Shortcut(Pad::B))
        ));
        assert!(hit_test(view, (1090., 664.)).is_none());
        view.mode = 8;
        view.count = 6;
        view.shortcuts = 7;
        assert!(hit_test(view, (205., 578.)).is_none());
        assert!(matches!(
            hit_test(view, (1020., 537.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        view.shortcuts = 5;
        assert!(matches!(
            hit_test(view, (1160., 537.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        assert!(matches!(
            hit_test(view, (1160., 612.)),
            Some(Intent::Row(1))
        ));
        view.choice = Some(0);
        assert!(hit_test(view, (1020., 612.)).is_none());
    }
    #[test]
    fn fusion_zoom_and_tab_actions_follow_the_visible_grid() {
        let mut view = View {
            page: Page::Units,
            mode: crate::fusion::SECOND,
            count: 28,
            row: 17,
            ready: true,
            ..View::default()
        };
        assert!(matches!(
            hit_test(view, (250., 449.)),
            Some(Intent::Row(13))
        ));
        assert!(matches!(hit_test(view, (250., 389.)), Some(Intent::Row(1))));
        view.mode = crate::fusion::COMPACT_SECOND;
        assert!(matches!(
            hit_test(view, (623., 593.)),
            Some(Intent::Row(27))
        ));
        assert!(matches!(
            hit_test(view, (421., 643.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        assert!(matches!(
            hit_test(view, (635., 643.)),
            Some(Intent::Shortcut(Pad::X))
        ));
    }
    #[test]
    fn fusion_animation_only_accepts_a_live_skip_button() {
        let mut v = View {
            page: Page::List,
            mode: crate::fusion::CEREMONY,
            ready: true,
            ..View::default()
        };
        assert!(matches!(
            hit_test(v, (1174., 49.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        assert!(hit_test(v, (1100., 681.)).is_none());
        v.ready = false;
        assert!(hit_test(v, (1174., 49.)).is_none());
    }
    #[test]
    fn app_sort_belongs_only_to_the_active_list() {
        let mut v = View {
            page: Page::List,
            mode: crate::camp::APP,
            ready: true,
            shortcuts: 0x120,
            count: 10,
            ..View::default()
        };
        let sort = (300., 520.);
        assert!(matches!(hit_test(v, sort), Some(Intent::Shortcut(Pad::X))));
        assert!(matches!(hit_test(v, (1110., 670.)), Some(Intent::Confirm)));
        v.shortcuts = 0;
        assert!(hit_test(v, sort).is_none());
        v.shortcuts = 0x120;
        v.choice = Some(0);
        v.count = 2;
        assert!(hit_test(v, sort).is_none());
        v.choice = None;
        v.mode = 106;
        assert!(hit_test(v, sort).is_none());
    }
    #[test]
    fn shop_sort_overlay_owns_the_cursor_until_dismissed() {
        let mut v = View {
            page: Page::List,
            mode: crate::shop::BUY + 3,
            ready: true,
            shortcuts: 0x357,
            count: 9,
            ..Default::default()
        };
        assert!(matches!(
            hit_test(v, (985., 55.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        assert!(matches!(hit_test(v, (806., 595.)), Some(Intent::Row(8))));
        v.mode = 106;
        v.count = 5;
        assert!(hit_test(v, (985., 55.)).is_none());
        assert!(matches!(hit_test(v, (806., 595.)), Some(Intent::Row(4))));
        v.ready = false;
        assert!(hit_test(v, (806., 595.)).is_none());
    }
    #[test]
    fn shop_sort_preserves_a_read_only_price_list() {
        let v = View {
            page: Page::List,
            mode: 106,
            ready: true,
            count: 5,
            sorting_stock: true,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (200., 193.)), Some(Intent::Row(0))));
        assert!(matches!(hit_test(v, (200., 380.)), Some(Intent::Row(4))));
        for p in [(890., 145.), (811., 204.), (890., 549.), (528., 224.)] {
            assert!(hit_test(v, p).is_none());
        }
    }
    #[test]
    fn field_skill_tabs_leave_both_help_and_back_clear() {
        let v = View {
            page: Page::List,
            mode: 2,
            ready: true,
            count: 11,
            shortcuts: 7,
            ..Default::default()
        };
        for (x, k) in [(110., Pad::L), (218., Pad::R), (359., Pad::X)] {
            assert!(matches!(hit_test(v,(x,302.)),Some(Intent::Shortcut(key)) if key==k));
        }
        assert!(hit_test(v, (720., 39.)).is_none());
        assert!(hit_test(v, (720., 302.)).is_none());
        assert!(hit_test(v, (1110., 410.)).is_none());
        assert!(hit_test(v, (720., 671.)).is_none());
        assert!(matches!(hit_test(v, (600., 671.)), Some(Intent::Row(10))));
        assert!(hit_test(v, (675., 671.)).is_none());
    }
    #[test]
    fn vendor_receipt_takes_over_the_list_and_its_keys() {
        let mut v = View {
            page: Page::List,
            mode: crate::shop::BUY + 7,
            ready: true,
            count: 10,
            shortcuts: 0xa00,
            ..Default::default()
        };
        assert!(matches!(
            hit_test(v, (426., 87.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(
            hit_test(v, (956., 146.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        assert!(matches!(hit_test(v, (854., 232.)), Some(Intent::Row(1))));
        v.shortcuts = 0x3c00;
        for xy in [(854., 232.), (931., 676.)] {
            assert!(hit_test(v, xy).is_none());
        }
        assert!(matches!(hit_test(v, (1111., 676.)), Some(Intent::Confirm)));
        assert!(matches!(
            hit_test(v, (406., 87.)),
            Some(Intent::Shortcut(Pad::L))
        ));
    }
    #[test]
    fn shop_script_can_advance_but_cannot_change_count() {
        let v = View {
            page: Page::List,
            mode: crate::shop::NUMBER + 8,
            ready: true,
            confirming: true,
            count: 10,
            row: 8,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (1170., 677.)), Some(Intent::Confirm)));
        for key in [480., 797.] {
            assert!(hit_test(v, (key + crate::shop::shift(v.mode) as f32, 50.)).is_none());
        }
    }
    #[test]
    fn equipment_tabs_and_rows_do_not_cover_the_status_comparison() {
        let mut v = View {
            page: Page::List,
            mode: 5,
            ready: true,
            count: 9,
            shortcuts: 0x327,
            ..Default::default()
        };
        let (x, y, _, h) = geometry(v);
        assert!(x > 700 && y - 65 >= 200 && y + 9 * h < 627);
        for (at, btn) in [
            (697., Pad::L),
            (854., Pad::R),
            (1043., Pad::Y),
            (1160., Pad::X),
        ] {
            assert!(matches!(hit_test(v,(at,37.)),Some(Intent::Shortcut(key)) if key==btn));
        }
        assert!(matches!(
            hit_test(v, (840., (y + 8 * h + 8) as f32)),
            Some(Intent::Row(8))
        ));
        assert!(hit_test(v, (987., 145.)).is_none());
        v.mode = 106;
        assert!(hit_test(v, (1160., 37.)).is_none());
        v.page = Page::Camp;
        v.mode = 5;
        v.count = 7;
        assert!(matches!(hit_test(v, (880., 435.)), Some(Intent::Row(6))));
        assert!(matches!(hit_test(v, (440., 160.)), Some(Intent::Row(1))));
        assert!(hit_test(v, (398., 160.)).is_none());
    }

    #[test]
    fn the_partner_line_cannot_trigger_an_invisible_confirm_button() {
        let mut v = View {
            page: Page::Battle,
            ready: true,
            mode: 8,
            count: 5,
            partner_line: true,
            battle_info: true,
            shortcuts: 0x227,
            ..Default::default()
        };
        assert!(hit_test(v, (1160., 671.)).is_none());
        assert!(hit_test(v, (1160., 611.)).is_none());
        assert!(hit_test(v, (125., 85.)).is_none());
        assert!(matches!(hit_test(v, (1160., 455.)), Some(Intent::Confirm)));
        assert!(matches!(hit_test(v, (1160., 520.)), Some(Intent::Row(1))));
        assert!(matches!(hit_test(v, (490., 520.)), Some(Intent::Row(0))));
        assert!(hit_test(v, (125., 289.)).is_none());
        v.battle_info = false;
        assert!(hit_test(v, (1160., 671.)).is_none());
        assert!(matches!(hit_test(v, (1160., 611.)), Some(Intent::Row(1))));
        assert!(matches!(hit_test(v, (1160., 540.)), Some(Intent::Confirm)));
    }

    #[test]
    fn party_commands_leave_the_partner_list_and_description_inert() {
        let v = View {
            page: Page::Camp,
            mode: 4,
            count: 5,
            ready: true,
            shortcuts: 0x2a0,
            ..View::default()
        };
        let (left, top, w, _) = geometry(v);
        for i in 0..5 {
            assert!(
                matches!(hit_test(v,((left+i*w+w/2) as f32,(top+25) as f32)),Some(Intent::Row(j)) if i==i32::from(j))
            );
        }
        assert!(hit_test(v, (338., 433.)).is_none());
        assert!(matches!(hit_test(v, (338., 544.)), Some(Intent::Row(1))));
        assert!(hit_test(v, (620., 641.)).is_none());
        assert!(hit_test(v, (1140., 680.)).is_none());
        assert!(matches!(
            hit_test(v, (914., 636.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
    }
    #[test]
    fn camp_shortcuts_require_matching_button_help() {
        let mut v = View {
            page: Page::Camp,
            mode: 1,
            ready: true,
            shortcuts: 0x3a0,
            count: 8,
            ..Default::default()
        };
        assert!(matches!(
            hit_test(v, (1110., 622.)),
            Some(Intent::Shortcut(Pad::X))
        ));
        v.shortcuts = 0xa0;
        assert!(hit_test(v, (1110., 622.)).is_none());
        assert!(matches!(
            hit_test(v, (897., 622.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
    }
    #[test]
    fn shop_shortcuts_stay_clear_of_the_guest_heading() {
        let v = View {
            page: Page::List,
            mode: crate::shop::BUY + 8,
            ready: true,
            shortcuts: 0x29b,
            ..Default::default()
        };
        assert!(hit_test(v, (445., 42.)).is_none());
        assert!(matches!(
            hit_test(v, (445., 109.)),
            Some(Intent::Shortcut(Pad::L))
        ));
        let v = View {
            mode: crate::shop::BUY,
            shortcuts: 0x323,
            ..v
        };
        assert!(hit_test(v, (420., 42.)).is_none());
        assert!(matches!(
            hit_test(v, (513., 42.)),
            Some(Intent::Shortcut(Pad::L))
        ));
    }
    #[test]
    fn current_equipment_replaces_the_pointer_grid() {
        let v = View {
            page: Page::List,
            mode: crate::shop::BUY + 3,
            ready: true,
            shortcuts: 0x357,
            count: 6,
            shop_current: true,
            ..Default::default()
        };
        assert!(hit_test(v, (806., 312.)).is_none());
        assert!(matches!(
            hit_test(v, (647., 157.)),
            Some(Intent::Shortcut(Pad::UP))
        ));
        assert!(matches!(
            hit_test(v, (888., 157.)),
            Some(Intent::Shortcut(Pad::DOWN))
        ));
        assert!(matches!(hit_test(v, (802., 157.)), Some(Intent::Confirm)));
        assert!(matches!(
            hit_test(v, (830., 55.)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        assert!(matches!(hit_test(v, (940., 682.)), Some(Intent::Back)));
    }
    #[test]
    fn quantity_clicks_cannot_sell_the_selected_row() {
        let v = View {
            page: Page::List,
            mode: crate::shop::NUMBER + 8,
            ready: true,
            count: 10,
            row: 8,
            ..Default::default()
        };
        assert!(hit_test(v, (750., 500.)).is_none());
        for (x, key) in [(417., Pad::DOWN), (716., Pad::UP)] {
            let mut nav = Navigation::default();
            let mut game = Game::default();
            game.view = v;
            assert!(nav.command(&game, v, hit_test(v, (x, 61.)).unwrap(), 11));
            for tick in 11..16 {
                let mut input = InputState::default();
                nav.apply(&game, &mut input, tick);
                assert_eq!(input.buttons, if tick < 15 { key } else { Pad::empty() });
            }
        }
    }
    #[test]
    fn partner_cards_and_skill_rows_use_independent_cursors() {
        let mut game = Game::default();
        game.view = View {
            page: Page::List,
            mode: crate::camp::PARTNER,
            count: 5,
            ready: true,
            ..Default::default()
        };
        game.list = Some(crate::inventory::List {
            main_partner: Some(0),
            ..Default::default()
        });
        assert!(!game.can_confirm());
        let prompt = View {
            count: 2,
            choice: Some(0),
            ..game.view
        };
        assert!(matches!(
            hit_test(prompt, (470., 447.)),
            Some(Intent::Row(1))
        ));
        assert!(hit_test(prompt, (705., 675.)).is_none());
        assert!(hit_test(prompt, (1000., 244.)).is_none());
        assert!(matches!(
            hit_test(game.view, (140., 503.)),
            Some(Intent::Row(4))
        ));
        assert!(hit_test(game.view, (550., 503.)).is_none());
        assert!(hit_test(game.view, (1100., 680.)).is_none());
        for count in 1..=12 {
            let view = View { count, ..game.view };
            let (x, y, w, h) = geometry(view);
            let cols = partner_cols(count);
            for row in 0..count {
                let i = i32::from(row);
                let point = (
                    (x + w * (i % i32::from(cols)) + w / 2) as f32,
                    (y + h * (i / i32::from(cols)) + h / 2) as f32,
                );
                assert!(matches!(hit_test(view,point),Some(Intent::Row(r)) if r==row));
            }
            assert!(y + h * i32::from(count.div_ceil(cols)) <= PARTNER_HELP);
            assert!(hit_test(view, (800., 480.)).is_none());
        }
        let mut nav = Navigation::default();
        assert!(nav.command(&game, game.view, Intent::Row(1), 10));
        let mut input = InputState::default();
        nav.apply(&game, &mut input, 11);
        assert_eq!(input.buttons, Pad::RIGHT);
        game.view.row = 1;
        assert!(game.can_confirm());
        game.view.mode = crate::database::PARTNER_SKILLS;
        game.view.count = 2;
        assert!(!game.can_confirm());
        assert!(hit_test(game.view, (166., 613.)).is_none());
        assert!(matches!(
            hit_test(game.view, (166., 388.)),
            Some(Intent::Row(1))
        ));
        assert!(matches!(
            hit_test(game.view, (295., 688.)),
            Some(Intent::Shortcut(Pad::LEFT))
        ));
    }
    #[test]
    fn database_readers_do_not_confirm_a_hidden_row() {
        let mut view = View {
            page: Page::List,
            mode: crate::database::PROFILE,
            count: 10,
            ready: true,
            ..Default::default()
        };
        assert!(hit_test(view, (150., 236.)).is_none());
        assert!(matches!(hit_test(view, (828., 687.)), Some(Intent::Back)));
        view.mode = crate::status::ORDER;
        // Six rows include an unlocked blank slot followed by End.
        view.count = 6;
        assert!(hit_test(view, (702., 249.)).is_none());
        assert!(matches!(hit_test(view, (702., 424.)), Some(Intent::Row(3))));
        assert!(matches!(hit_test(view, (702., 459.)), Some(Intent::Row(4))));
        assert!(matches!(
            hit_test(view, (710., 683.)),
            Some(Intent::Confirm)
        ));
        view.choice = Some(0);
        view.count = 2;
        assert!(hit_test(view, (710., 683.)).is_none());
    }
    #[test]
    fn discard_message_blocks_skill_rows_until_the_answers_are_live() {
        let mut v = View {
            page: Page::List,
            mode: crate::results::REPLACE,
            confirming: true,
            count: 7,
            row: 1,
            shortcuts: 18944,
            ..Default::default()
        };
        assert!(hit_test(v, (997., 159.)).is_none());
        assert!(hit_test(v, (568., 431.)).is_none());
        assert!(matches!(hit_test(v, (1031., 676.)), Some(Intent::Confirm)));
        assert!(matches!(hit_test(v, (824., 676.)), Some(Intent::Back)));
        v.choice = Some(0);
        v.count = 2;
        assert!(hit_test(v, (568., 431.)).is_none());
        v.ready = true;
        assert!(matches!(hit_test(v, (568., 431.)), Some(Intent::Row(1))));
        assert!(hit_test(v, (997., 159.)).is_none());
    }

    #[test]
    fn evolution_confirmations_keep_the_skills_visible_but_block_their_clicks() {
        let mut v = View {
            page: Page::List,
            mode: crate::results::REPLACE,
            ready: true,
            count: 5,
            shortcuts: 18944,
            ..Default::default()
        };
        for i in 0..5 {
            let y = 119. + 40. * f32::from(i);
            assert!(matches!(hit_test(v, (997., y)), Some(Intent::Row(row)) if row == i));
        }
        v.choice = Some(0);
        v.count = 2;
        assert!(hit_test(v, (997., 179.)).is_none());
        assert!(matches!(hit_test(v, (568., 431.)), Some(Intent::Row(1))));
        assert!(matches!(
            hit_test(v, (645., 676.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(hit_test(v, (824., 676.)), Some(Intent::Back)));
        assert!(matches!(hit_test(v, (1031., 676.)), Some(Intent::Confirm)));
        assert!(hit_test(v, (1198., 676.)).is_none());
    }
    #[test]
    fn fusion_slots_and_parents_only_take_clicks_when_focused() {
        let mut v = View {
            page: Page::List,
            mode: crate::fusion::INHERIT,
            ready: true,
            count: 4,
            ..Default::default()
        };
        let check = |v: View, other_mode| {
            let (x, y, w, h) = geometry(v);
            let (other, _, _, _) = geometry(View {
                mode: other_mode,
                ..v
            });
            for row in 0..v.count {
                let cursor = View { row, ..v };
                let top = y + i32::from(row) * h;
                for p in [(x - 15, top - 2), (x + w - 1, top + h + 1)] {
                    assert!(
                        matches!(hit_test(cursor,(p.0 as f32,p.1 as f32)),Some(Intent::Row(n)) if n==row)
                    );
                }
                assert!(hit_test(cursor, ((other + 25) as f32, (top + 5) as f32)).is_none());
            }
            assert!(hit_test(v, (1060., 210.)).is_none());
            assert!(matches!(
                hit_test(v, (85., 300.)),
                Some(Intent::Shortcut(Pad::X))
            ));
            let busy = View { ready: false, ..v };
            assert!(hit_test(busy, (85., 300.)).is_none());
            assert!(hit_test(busy, (x as f32, y as f32)).is_none());
        };
        check(v, crate::fusion::PARENTS);
        v.mode = crate::fusion::PARENTS;
        v.count = 10;
        check(v, crate::fusion::INHERIT);
    }
    #[test]
    fn overwrite_rows_only_take_clicks_after_the_question() {
        let mut v = View {
            page: Page::Save,
            mode: 11,
            choice: Some(0),
            count: 2,
            shortcuts: 0x4a00,
            ..Default::default()
        };
        let (x, y, w, h) = geometry(v);
        let click = |i: i32| ((x + w / 2) as f32, (y + i * h + h / 2) as f32);
        assert!(v.reading_question());
        assert!(hit_test(v, click(0)).is_none());
        v.ready = true;
        assert!(!v.reading_question());
        assert!(matches!(hit_test(v, click(0)), Some(Intent::Row(0))));
        assert!(matches!(hit_test(v, click(1)), Some(Intent::Row(1))));
        assert!(hit_test(v, (900., 430.)).is_none());
    }
    #[test]
    fn cathedral_shortcuts_stay_clear_of_mido_and_the_dialogue() {
        let view = View {
            page: Page::Camp,
            mode: 8,
            count: 4,
            ready: true,
            ..Default::default()
        };
        let (l, t, w, _) = geometry(view);
        for i in 0..4 {
            assert!(
                matches!(hit_test(view,((l+i*w+w/2) as f32,(t+40) as f32)),Some(Intent::Row(row)) if i32::from(row)==i)
            );
        }
        assert!(matches!(hit_test(view, (170., 476.)), Some(Intent::Back)));
        assert!(matches!(
            hit_test(view, (420., 476.)),
            Some(Intent::Confirm)
        ));
        for p in [
            (623., 403.),
            (623., 442.),
            (1032., 410.),
            (1112., 485.),
            (998., 486.),
        ] {
            assert!(hit_test(view, p).is_none());
        }
    }
    #[test]
    fn cathedral_rows_and_tabs_share_the_visible_hit_regions() {
        let mut v = View {
            page: Page::List,
            ready: true,
            mode: crate::fusion::RECOMMENDED,
            count: 2,
            ..Default::default()
        };
        assert!(matches!(hit_test(v, (711., 430.)), Some(Intent::Row(1))));
        assert!(hit_test(v, (711., 270.)).is_none());
        v.mode = crate::fusion::BOOK;
        v.count = 10;
        assert!(hit_test(v, (780., 515.)).is_none());
        assert!(matches!(hit_test(v, (230., 517.)), Some(Intent::Row(9))));
        assert!(hit_test(v, (780., 545.)).is_none());
        assert!(hit_test(v, (230., 550.)).is_none());
        let (x, top, w, step) = geometry(v);
        assert!(top + step * 10 + 16 + 78 < 219 * 3);
        assert!(x + w + 24 < BOOK_STATS_X);
        let (left, toolbar) = crate::database::action_origin(v);
        let left = left as f32;
        assert!(matches!(
            hit_test(v, (left + 330., (toolbar + 22) as f32)),
            Some(Intent::Shortcut(Pad::Y))
        ));
        assert!(matches!(
            hit_test(v, (left + 494., (toolbar + 22) as f32)),
            Some(Intent::Shortcut(Pad::X))
        ));
    }
    #[test]
    fn whisper_keys_follow_the_guest_even_while_confirming_end() {
        let mut v = View {
            page: Page::Whisper,
            mode: 3,
            count: 5,
            ready: true,
            shortcuts: (1 << 11) | crate::actions::CONFIRM,
            ..Default::default()
        };
        assert!(matches!(
            hit_test(v, (800., 675.)),
            Some(Intent::Shortcut(Pad::R))
        ));
        assert!(matches!(hit_test(v, (995., 675.)), Some(Intent::Confirm)));
        assert!(hit_test(v, (1150., 675.)).is_none());
        v.shortcuts |= 1 << 14;
        for mode in [4, 3, 100] {
            v.mode = mode;
            v.choice = (mode == 100).then_some(0);
            assert!(matches!(
                hit_test(v, (640., 675.)),
                Some(Intent::Shortcut(Pad::R))
            ));
            assert!(matches!(hit_test(v, (800., 675.)), Some(Intent::Back)));
            assert!(matches!(hit_test(v, (995., 675.)), Some(Intent::Confirm)));
        }
        // The queued end question still needs OK. The locked skill
        // picker has no such action after the question goes away.
        v.ready = false;
        v.count = 2;
        assert!(matches!(hit_test(v, (995., 675.)), Some(Intent::Confirm)));
        v.choice = None;
        assert!(hit_test(v, (995., 675.)).is_none());
    }
    #[test]
    fn teaching_only_clicks_in_the_active_column() {
        let mut v = View {
            page: Page::Whisper,
            mode: 3,
            count: 3,
            ready: true,
            ..Default::default()
        };
        assert!(hit_test(v, (140., 173.)).is_none());
        assert!(matches!(hit_test(v, (912., 210.)), Some(Intent::Row(2))));
        v.mode = 4;
        assert!(hit_test(v, (912., 210.)).is_none());
        assert!(matches!(hit_test(v, (140., 173.)), Some(Intent::Row(1))));
    }
    #[test]
    fn empty_and_replaced_slots_are_inert() {
        let mut game = Game::default();
        game.view = View {
            page: Page::Load,
            mode: 4,
            count: 5,
            ready: true,
            ..Default::default()
        };
        let mut nav = Navigation::default();
        let mut input = InputState {
            buttons: Pad::A,
            touch: Some((0, 0)),
            ..Default::default()
        };
        nav.apply(&game, &mut input, 1);
        assert!(input.buttons.is_empty() && input.touch.is_none());
        assert!(!nav.command(&game, game.view, Intent::Confirm, 2));
        let seen = game.view;
        assert!(nav.command(&game, seen, Intent::Row(1), 3));
        nav.apply(&game, &mut input, 3);
        assert_eq!(input.buttons, Pad::DOWN);
        game.view.epoch += 1;
        assert!(!nav.command(&game, seen, Intent::Back, 4));
        let mut input = InputState::default();
        nav.apply(&game, &mut input, 4);
        assert!(input.buttons.is_empty());
    }
}
