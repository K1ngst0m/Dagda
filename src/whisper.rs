//! The level-up process keeps an editable skill set until the player
//! finishes teaching. Reading the save's hero record here would show stale skills.
use crate::{
    battle::{skill_name, unit},
    data::half,
    game::{word, words},
    inventory::{skill_icon, teaching_skill, Entry, SkillInfo},
};
use zakuro_core::memory::Memory;
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Slot {
    #[serde(flatten)]
    pub entry: Entry,
    pub skill: SkillInfo,
    pub blocked: bool,
    pub boosted: bool,
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Whisper {
    pub names: [String; 2],
    pub slots: [Vec<Slot>; 2],
    pub mode: u8,
    pub row: u8,
    pub source: u8,
    pub help: Vec<String>,
}
// Both columns show zero MP for passives, but they cannot be taught.
// The empty hero slot and End have neither a cost nor a skill.
fn lesson(id: u16, active: impl FnOnce() -> Option<SkillInfo>) -> (SkillInfo, bool) {
    match id {
        0 | u16::MAX => (SkillInfo::default(), false),
        401.. => (
            SkillInfo {
                cost: Some(0),
                ..Default::default()
            },
            false,
        ),
        _ => {
            let skill = active().unwrap_or_default();
            let teachable = skill.cost.is_some();
            (skill, teachable)
        }
    }
}

#[test]
fn passive_cost_does_not_make_a_skill_teachable() {
    for id in [441, 466, 494] {
        let (skill, teachable) = lesson(id, || None);
        assert_eq!(skill.cost, Some(0));
        assert!(!teachable);
    }
    assert_eq!(lesson(0, || None).0.cost, None);
    assert_eq!(lesson(u16::MAX, || None).0.cost, None);
    assert_eq!(lesson(24, || None).0.cost, None);
    let (skill, teachable) = lesson(24, || {
        Some(SkillInfo {
            cost: Some(48),
            rank: 1,
            ..Default::default()
        })
    });
    assert_eq!((skill.cost, skill.rank, teachable), (Some(48), 1, true));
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
        let work = words::<0xe8>(m, p.checked_add(0x75dc)?)?;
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
                    crate::i18n::END.into()
                } else if id == 0 {
                    "—".into()
                } else {
                    skill_name(m, id)
                };
                // The left grid stages rank increases before they reach the save.
                // +0xc8 holds the skill ids, followed by the eight upgrade flags.
                let boosted = !teach && id != 0 && half(&work, 0xd8 + i * 2) != 0;
                let (skill, teachable) = lesson(id, || {
                    teaching_skill(m, if teach { index } else { -1 }, id, boosted)
                });
                let blocked = teach
                    && !end
                    && (!teachable || slots[0].iter().any(|s: &Slot| s.entry.id == id));
                slots[side].push(Slot {
                    entry: Entry {
                        id,
                        name,
                        icon: skill_icon(m, id),
                        ..Entry::default()
                    },
                    skill,
                    blocked,
                    boosted,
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
