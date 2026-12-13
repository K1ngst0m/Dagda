//! Screens owned by the shop process. The original controller remains
//! responsible for transactions, affordability, preview and confirmation.
use crate::{
    data::half,
    game::{word, words},
    inventory::{gear_value, item, price, List},
    menu::help,
};
use zakuro_core::memory::Memory;
pub const APPRAISE: u8 = 120;
pub const BUY: u8 = 121;
pub const NUMBER: u8 = 131;

// In the dressing room the wallet is on the left. In Buy/Sell it is on
// the right. Keep hit testing and the visible quantity buttons together.
pub fn shift(mode: u8) -> i32 {
    if fitting(mode) {
        0
    } else {
        -85
    }
}
// On the wide item list, leave the entire top strip for the guest
// shop name. The fitting room needs the strip above its taller list.
pub fn bar_top(mode: u8) -> i32 {
    if fitting(mode) {
        24
    } else {
        54
    }
}
pub fn fitting(mode: u8) -> bool {
    (BUY..BUY + 7).contains(&mode) || (NUMBER..NUMBER + 7).contains(&mode)
}
pub fn choosing(mode: u8) -> bool {
    (NUMBER..=NUMBER + 8).contains(&mode)
}
fn cost(base: u32, flags: u16, triple: bool) -> Option<u32> {
    let price = if flags & 2 != 0 {
        base.checked_mul(u32::from((flags >> 2) & 255))? / 100
    } else {
        base
    };
    price.checked_mul(if triple { 3 } else { 1 })
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Fitting {
    pub current: String,
    pub stat: &'static str,
    pub value: i32,
    pub preview: Vec<Option<i32>>,
}
fn equipped(m: &Memory, slot: u32) -> Option<Fitting> {
    let stat = match slot {
        0..=2 => crate::i18n::POWER,
        3..=5 => "HP",
        6 => "MP",
        _ => return None,
    };
    let gear = words::<16>(m, m.plain_read32(0x57f69c)?.checked_add(0x90)?)?;
    let id = half(&gear, slot as usize * 2);
    Some(Fitting {
        current: item(m, id).map(|v| v.name).unwrap_or_else(|| "—".into()),
        stat,
        value: gear_value(m, id, slot).unwrap_or_default(),
        preview: Vec::new(),
    })
}
pub fn read(m: &Memory) -> Option<List> {
    let shop = words::<28>(m, m.plain_read32(0x588f98)?)?;
    if shop[4] != 0 || shop[5] > 2 {
        return None;
    }
    let base = word(&shop, 0x18);
    if !(0x100000..0x40000000).contains(&base) {
        return None;
    }
    let header = words::<36>(m, base)?;
    let flags = word(&header, 0);
    let state = word(&header, 4);
    if state >= 22 || flags & 0xf00 == 0 {
        return None;
    }
    let appraise = flags & 0x100 != 0;
    // While the store waits in state 10 the shared sort controller
    // owns the cursor. The item list remains allocated behind it.
    if state == 10 {
        return crate::inventory::sort_menu(m);
    }
    let panel = words::<32>(m, base + 0xb40)?;
    let slot = if appraise { 0 } else { word(&panel, 0) };
    let labels = [
        crate::i18n::WEAPON,
        crate::i18n::GUN,
        crate::i18n::AMMO,
        crate::i18n::HEADGEAR,
        crate::i18n::ARMOR,
        crate::i18n::LEGS,
        crate::i18n::ACCESSORY,
        crate::i18n::ITEMS,
        crate::i18n::SELL,
    ];
    let label = labels.get(slot as usize)?;
    let cursor = words::<0x74>(
        m,
        base + if appraise {
            0x9f88
        } else {
            0xb60 + slot * 0x74
        },
    )?;
    let total = word(&cursor, 8);
    let visible = word(&cursor, 4);
    let column = if cursor[0] == 1 { 0x58 } else { 0x30 };
    let start = word(&cursor, column + 4);
    let row = word(&cursor, column);
    if total > 1024
        || start > total
        || !(1..=12).contains(&visible)
        || row >= visible
        || (total != 0 && start + row >= total)
    {
        return None;
    }
    let sell = slot == 8;
    let quantity = flags & 0x1000 != 0;
    let triple = !sell
        && !appraise
        && m.plain_read32(m.plain_read32(0x57f69c)?.checked_add(0x27ec4)?)? & 255 == 4;
    let mut fitting = if appraise { None } else { equipped(m, slot) };
    let mut entries = Vec::new();
    for i in start..(start + visible).min(total) {
        if appraise {
            let at = base + 0x9ffc + 6 * i;
            let r = words::<8>(m, at & !3)?;
            let offset = (at & 2) as usize;
            let first = half(&r, offset);
            let id = half(&r, offset + 2);
            let count = half(&r, offset + 4);
            if first == 0 {
                break;
            }
            let mut e = item(m, id).or_else(|| item(m, first))?;
            e.detail = if let Some(p) = price(m, id, true) {
                format!("{p}    ×{count}")
            } else {
                format!("×{count}")
            };
            entries.push(e);
        } else {
            let at = base + 0xf74 + slot * 0x1002 + i * 4;
            let r = words::<8>(m, at & !3)?;
            let offset = (at & 2) as usize;
            let id = half(&r, offset);
            let mut e = item(m, id)?;
            if let Some(fit) = &mut fitting {
                fit.preview.push(gear_value(m, id, slot));
            }
            let p = cost(price(m, id, sell)?, half(&r, offset + 2), triple)?;
            let held = e.detail.rsplit('×').next()?.trim();
            e.detail = format!("{p}    ×{held}");
            entries.push(e);
        }
    }
    let heading = if appraise {
        crate::i18n::APPRAISAL.to_owned()
    } else {
        label.to_string()
    };
    let ready = if quantity {
        // The quantity widget owns 2. Its confirmation script (6) can
        // still take A/B, but must not receive another quantity change.
        matches!(word(&header, 8), 2 | 6)
    } else if appraise {
        state == 4 || state == 3 && word(&header, 8) == 4
    } else {
        matches!(state, 7 | 8 | 9 | 11 | 12 | 13 | 17 | 18)
    };
    Some(List {
        mode: if appraise {
            APPRAISE
        } else if quantity {
            NUMBER + slot as u8
        } else {
            BUY + slot as u8
        },
        heading,
        fitting,
        confirming: quantity && word(&header, 8) == 6,
        quantity: quantity.then(|| (word(&panel, 8), word(&panel, 12))),
        entries,
        ready: ready && total > 0,
        row: row as u8,
        start: start as u16,
        total: total as u16,
        help: help(m),
        ..Default::default()
    })
}
#[cfg(test)]
mod tests {
    #[test]
    fn discount_before_difficulty() {
        assert_eq!(super::cost(101, 50 << 2 | 2, true), Some(150));
        assert_eq!(super::cost(101, 0, false), Some(101));
    }
}
