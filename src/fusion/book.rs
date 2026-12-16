use super::{card, registered};
use crate::{
    data::half,
    database,
    game::{word, words},
    inventory::List,
};
use zakuro_core::memory::Memory;

pub const BOOK: u8 = 107;
pub const REGISTER: u8 = 162;
pub const PREVIOUS: u8 = 163;

// The visible grid is ten rows. The second grid has the absolute
// position, which is not the cursor when scrolled to the end.
fn window(grid: &[u8; 12]) -> Option<(u32, u32, u32)> {
    let (n, row, first) = (word(grid, 0), word(grid, 4), word(grid, 8));
    (n <= 1000 && first < n && row < (n - first).min(10)).then_some((n, row, first))
}
pub fn book(m: &Memory, register: bool) -> Option<List> {
    // 0x2982b4 installs a separately allocated controller. Its distance
    // from the parent changes with the allocation history.
    let owner = m.plain_read32(0x57f0bc)?;
    let p = m.plain_read32(owner.checked_add(0x18)?)?;
    if !(0x100000..0x40000000).contains(&p) {
        return None;
    }
    let (total, row, first) = window(&words(m, p + 0x4c)?)?;
    let control = m.plain_read32(p + 0x860)?;
    if (control & 0xff) != u32::from(register) {
        return None;
    }
    let current = register && control & 0x100 != 0;
    let state = m.plain_read32(p + 0xa874)?;
    let all = state & 0x10000 != 0;
    let closing = state & 0xffff == 9;
    let status = m
        .plain_read32(0x588fe8)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let tab = m.plain_read32(status + 0x518)?;
    if matches!(tab, 3 | 0x18) && closing {
        let id = m.plain_read32(status + 0x598)? as u16;
        if !register && !registered(m, id)? {
            return Some(if tab == 3 {
                database::grid(database::SKILLS, crate::i18n::SKILLS, 0, 0, 0)
            } else {
                database::profile(m, id, crate::i18n::PROFILE, 0, 0)
            });
        }
        if tab == 0x18 {
            return database::status_tab(m, status, 5);
        }
        let mut result = database::status_tab(m, status, 3)?;
        for (skill, entry) in result.skills.iter_mut().zip(&result.entries) {
            *skill = crate::inventory::preview_skill(m, id, entry.id).unwrap_or_default();
        }
        result.learnable = crate::inventory::learnable(m, status)?;
        return Some(result);
    }
    let (mode, title) = if current {
        (REGISTER, crate::i18n::REGISTER)
    } else if register {
        (PREVIOUS, crate::i18n::REGISTERED_DATA)
    } else if all {
        (BOOK, crate::i18n::ALL_DEMONS)
    } else {
        (BOOK, crate::i18n::REGISTERED)
    };
    let mut list = database::grid(mode, title, total, first, row);
    // Mido starts speaking before the choice cursor exists. The ten-row
    // controller still publishes the last selection throughout the quote.
    list.confirming = m
        .plain_read32(0x57f58c)
        .filter(|p| (0x100000..0x40000000).contains(p))
        .and_then(|p| m.plain_read32(p + 8))
        .is_some_and(|phase| phase & 255 != 0);
    // On Back the cursor and all ten records survive the return to
    // Mido. End interaction as soon as the list starts to close.
    if list.confirming || (closing && tab == 0) {
        list.ready = false;
    }
    if !register {
        let count = m.plain_read32(p + 0xa86c)?;
        let capacity = m.plain_read32(p + 0xa868)? >> 16;
        if capacity > 0 && count <= capacity {
            list.heading = crate::i18n::compendium(count * 100 / capacity, title);
        }
    }
    for i in first..total.min(first + 10) {
        let raw = words::<32>(m, p + 0x868 + i * 32)?;
        let id = half(&raw, 0);
        // All Demons includes real records and prices even for undiscovered demons.
        let hidden = !register && !registered(m, id)?;
        let level = half(&raw, if current { 14 } else { 12 });
        list.entries.push(card(m, id, Some(level), hidden)?);
        list.secondary.push(if hidden {
            "???".into()
        } else if current {
            // The row's raw price is the OLD registration. The current
            // quote at 0x4a4000 includes the prospective skill set and level.
            let value = words::<12>(m, 0x5e1d48 + 32 * (i - first))?;
            quote(&value).map_or_else(|| "—".to_owned(), |v| v.to_string())
        } else {
            word(&raw, 8).to_string()
        });
    }
    list.help = crate::menu::help(m);
    Some(list)
}
#[test]
fn compendium_scroll_keeps_the_last_row_and_rejects_invalid_windows() {
    let mut grid = [0u8; 12];
    for (i, value) in [410u32, 9, 400].into_iter().enumerate() {
        grid[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    assert_eq!(window(&grid), Some((410, 9, 400)));
    grid[4] = 10;
    assert_eq!(window(&grid), None);
    grid[8..].fill(255);
    assert_eq!(window(&grid), None);
}

fn quote(raw: &[u8]) -> Option<u32> {
    let end = raw.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&raw[..end]).ok()?.trim().parse().ok()
}

#[test]
fn only_the_current_numeric_quote_is_shown() {
    assert_eq!(quote(b"    3125\0old"), Some(3125));
    assert_eq!(quote(b"    7139"), None);
    assert_eq!(quote(b"  ???\0"), None);
}
