//! The level-up process keeps an editable skill set until the player
//! finishes teaching. Reading the save's hero record here would show stale skills.
use crate::{
    battle::{skill_name, unit},
    data::half,
    game::{word, words},
    inventory::{base_cost, skill_cost, skill_icon, Entry},
};
use zakuro_core::memory::Memory;
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Whisper {
    pub names: [String; 2],
    pub slots: [Vec<Entry>; 2],
    pub mode: u8,
    pub row: u8,
    pub source: u8,
    pub help: Vec<String>,
}
impl Whisper {
    pub fn read(m: &Memory, p: u32) -> Option<Self> {
        let phase = m.plain_read32(p.checked_add(0x436c)?)?;
        if !matches!(phase, 3..=5 | 10 | 100 | 101) {
            return None;
        }
        let nth = m.plain_read32(p.checked_add(0x74c0)?)?;
        if nth >= 24 {
            return None;
        }
        let index = m.plain_read32(p.checked_add(0x442c + nth * 0x150)?)? as u8 as i8 as i16;
        if !(0..24).contains(&index) {
            return None;
        }
        let root = m.plain_read32(0x57f69c)?;
        let names = [unit(m, root, -1)?.name, unit(m, root, index)?.name];
        let work = words::<0xd8>(m, p.checked_add(0x75dc)?)?;
        let from = words::<16>(m, root.checked_add(0xf4 + 0x12c * index as u32 + 0x34)?)?;
        let mut slots = [vec![], vec![]];
        for side in 0..2 {
            let n = word(&work, side * 0x64 + 0x10);
            if n == 0 || n > 8 + side as u32 {
                return None;
            }
            let teach = side == 1;
            for i in 0..n as usize {
                let end = teach && i + 1 == n as usize;
                let id = if end {
                    0
                } else if teach {
                    half(&from, i * 2)
                } else {
                    half(&work, 0xc8 + i * 2)
                };
                let name = if end {
                    "End".into()
                } else if id == 0 {
                    "—".into()
                } else {
                    skill_name(m, id)
                };
                let detail = if id == 0 {
                    String::new()
                } else {
                    let cost = match base_cost(m, id) {
                        Some(0) => 0,
                        _ => skill_cost(m, if teach { index } else { -1 }, id).unwrap_or_default(),
                    };
                    format!("{cost} MP")
                };
                slots[side].push(Entry {
                    id,
                    name,
                    detail,
                    icon: (id != 0).then(|| skill_icon(m, id)).flatten(),
                });
            }
        }
        let cursor = |side: usize| -> Option<u8> {
            let n = word(&work, 0x20 + 0x64 * side);
            (n < slots[side].len() as u32).then_some(n as u8)
        };
        let source = cursor(1)?;
        let row = if phase == 4 { cursor(0)? } else { source };
        Some(Self {
            names,
            slots,
            row,
            source,
            mode: phase as u8,
            help: crate::menu::help(m),
        })
    }
}
