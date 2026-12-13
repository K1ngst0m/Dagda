//! Convert only content authenticated by the revision-specific path manifest.
use super::*;
use crate::game::word;

fn messages(d: &[u8]) -> impl Iterator<Item = (usize, u32, std::ops::Range<usize>)> + '_ {
    let (start, end) = message::directory(d).expect("authenticated MSG2");
    (start..end).step_by(16).map(move |p| {
        let pos = word(d, p + 8) as usize;
        (p, word(d, p), pos..pos + word(d, p + 4) as usize)
    })
}

// Separate two-byte printable runs from command operands. Strip the donor's
// ruby annotations, retaining the base spelling. Preserve USA commands verbatim.
fn runs(d: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    let mut p = 0;
    let mut ruby = false;
    while p + 1 < d.len() {
        if d[p] == 0xf8 {
            let args = arguments(d[p + 1]);
            match d[p + 1] {
                0x17 => ruby = true,
                0x18 => ruby = false,
                _ => {}
            }
            p += 2 + args * 2;
        } else if !ruby && matches!(d[p],0x81..=0x9f|0xe0..=0xef) {
            let start = p;
            while p + 1 < d.len() && matches!(d[p],0x81..=0x9f|0xe0..=0xef) {
                p += 2
            }
            spans.push(start..p);
        } else {
            p += 2
        }
    }
    spans
}

// A substitution can be at the beginning of a Japanese sentence even if its
// English counterpart is in the middle. Keep explicit empty slots around
// commands. When the opcode streams agree, copy only the donor's text.
fn aligned(usa: &[u8], jp: &[u8]) -> Option<Vec<u8>> {
    fn slots(d: &[u8]) -> Option<(Vec<Vec<u8>>, Vec<&[u8]>)> {
        let mut text = vec![Vec::new()];
        let mut commands = vec![];
        let mut i = 0;
        let mut ruby = false;
        while i < d.len() {
            let code = d.get(i..i + 2)?;
            if code[0] == 0xf8 && matches!(code[1], 0x16..=0x18) {
                ruby = code[1] == 0x17;
                i += 2;
                continue;
            }
            if matches!(code[0],0x81..=0x9f|0xe0..=0xef) {
                if !ruby {
                    text.last_mut()?.extend_from_slice(code)
                }
                i += 2;
            } else {
                let n = if code[0] == 0xf8 {
                    2 + arguments(code[1]) * 2
                } else {
                    2
                };
                commands.push(d.get(i..i + n)?);
                text.push(Vec::new());
                i += n;
            }
        }
        Some((text, commands))
    }
    let (_, old) = slots(usa)?;
    let (mut words, mut new) = slots(jp)?;
    // BattleUI uses count before element in the US. Rephrase the two
    // fragments to keep both US parameter indices in their original slots.
    if old.starts_with(&[
        &[0xf8, 0x7d, 3, 0][..],
        &[0xf8, 0x7d, 4, 0][..],
        &[0xf8, 1][..],
    ]) && new.starts_with(&[
        &[0xf8, 0x7d, 4, 0][..],
        &[0xf8, 0x7d, 3, 0][..],
        &[0xf8, 1][..],
    ]) {
        new.swap(0, 1);
        words[1] = encoding_rs::SHIFT_JIS.encode("回の").0.into_owned();
        words[2] = encoding_rs::SHIFT_JIS.encode("属性攻撃").0.into_owned();
    }
    if old.len() != new.len()
        || old
            .iter()
            .zip(new)
            .any(|(a, b)| a[..2] != b[..2] || a[0] == 0xf8 && a[1] == 0x7d && *a != b)
    {
        return None;
    }
    let mut out = Vec::new();
    for (i, word) in words.into_iter().enumerate() {
        out.extend(word);
        if let Some(command) = old.get(i) {
            out.extend_from_slice(command)
        }
    }
    Some(out)
}

fn arguments(op: u8) -> usize {
    match op {
        0x01 | 0x02 | 0x12 | 0x16..=0x18 | 0x7e => 0,
        0x13 | 0x7b => 4,
        0x14 => 2,
        0x1b => 6,
        _ => 1,
    }
}

#[test]
fn substitution_can_move_to_initial_position() {
    let old = [0x82, 0x60, 0xf8, 0x7d, 14, 0, 0x82, 0x61, 0xff, 0xff];
    let new = [0xf8, 0x7d, 14, 0, 0x82, 0xa0, 0xff, 0xff];
    assert_eq!(merge_body(&old, &new), new);
}

fn merge_body(usa: &[u8], jp: &[u8]) -> Vec<u8> {
    // Keep speaker names separate from dialogue, including when JP and
    // US line breaks differ. A zero word terminates the name.
    let split = |d: &[u8]| {
        d.starts_with(&[0xf8, 0x12])
            .then(|| {
                d.chunks_exact(2)
                    .position(|pair| pair == [0, 0])
                    .map(|i| 2 * i + 2)
            })
            .flatten()
    };
    if let (Some(a), Some(b)) = (split(usa), split(jp)) {
        if let Some(mut name) = aligned(&usa[..a], &jp[..b]) {
            name.extend(merge_body(&usa[a..], &jp[b..]));
            return name;
        }
    }
    let old = runs(usa);
    let new = runs(jp);
    if old.is_empty() || new.is_empty() {
        return usa.to_vec();
    }
    if let Some(body) = aligned(usa, jp) {
        return body;
    }
    let mut out = Vec::new();
    let mut offset = 0;
    let chars = new.iter().map(|r| r.len() / 2).sum::<usize>();
    let total = old.iter().map(|r| r.len() / 2).sum::<usize>();
    let flat: Vec<_> = new
        .iter()
        .flat_map(|r| jp[r.clone()].iter().copied())
        .collect();
    let (mut before, mut used) = (0, 0);
    for (i, r) in old.iter().enumerate() {
        out.extend_from_slice(&usa[offset..r.start]);
        before += r.len() / 2;
        if old.len() == new.len() {
            out.extend_from_slice(&jp[new[i].clone()])
        } else {
            let end = (before * chars + total / 2) / total;
            out.extend_from_slice(&flat[used * 2..end * 2]);
            used = end;
        }
        offset = r.end;
    }
    out.extend_from_slice(&usa[offset..]);
    out
}

// The add-on error file has a sparse MSG2 directory, but uses little
// endian Unicode with LF separators instead of the game's SJIS bytecode.
// Keep the USA line budget and terminator, padding unused final lines.
fn unicode_body(usa: &[u8], jp: &[u8]) -> Option<Vec<u8>> {
    fn lines(data: &[u8]) -> Option<(usize, &[u8])> {
        let body = data.strip_suffix(&[0, 0])?;
        if body.len() % 2 != 0 {
            return None;
        }
        let mut n = 0;
        for ch in char::decode_utf16(
            body.chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]])),
        ) {
            match ch.ok()? {
                '\n' => n += 1,
                c if c.is_control() => return None,
                _ => {}
            }
        }
        Some((n, body))
    }
    let (capacity, _) = lines(usa)?;
    let (used, text) = lines(jp)?;
    let mut out = text.to_vec();
    for _ in 0..capacity.checked_sub(used)? {
        out.extend_from_slice(&[10, 0]);
    }
    out.extend_from_slice(&[0, 0]);
    Some(out)
}

#[test]
fn unicode_messages_keep_the_us_line_budget() {
    let bytes = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let us = bytes("Ａ\nＢ\0");
    assert_eq!(unicode_body(&us, &bytes("確認\0")), Some(bytes("確認\n\0")));
    assert!(unicode_body(&us, &bytes("甲\n乙\n丙\0")).is_none());
    assert!(unicode_body(&us, &[0, 216, 0, 0]).is_none());
    assert!(unicode_body(&us, &bytes("甲\0乙\0")).is_none());
}

fn mbm(usa: &[u8], jp: &[u8], unicode: bool) -> Vec<u8> {
    let mut lookup = BTreeMap::new();
    for (_, id, r) in messages(jp).filter(|v| !v.2.is_empty()) {
        lookup
            .entry(id)
            .and_modify(|v| *v = None)
            .or_insert(Some(&jp[r]));
    }
    let mut out = Vec::new();
    let mut cursor = 0;
    for (at, id, r) in messages(usa).filter(|v| !v.2.is_empty()) {
        out.extend_from_slice(&usa[cursor..r.start]);
        let pos = out.len();
        let body = &usa[r.clone()];
        if let Some(Some(other)) = lookup.get(&id) {
            if unicode {
                out.extend(unicode_body(body, other).unwrap_or_else(|| body.to_vec()));
            } else {
                out.extend(merge_body(body, other));
            }
        } else {
            out.extend_from_slice(body)
        }
        let size = (out.len() - pos) as u32;
        out[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
        out[at + 8..at + 12].copy_from_slice(&(pos as u32).to_le_bytes());
        cursor = r.end;
    }
    out.extend_from_slice(&usa[cursor..]);
    let size = (out.len() + word(usa, 12) as usize - usa.len()) as u32;
    out[12..16].copy_from_slice(&size.to_le_bytes());
    out
}

// USA byte offset/capacity and JP byte offset/capacity. Never copy a
// section, even where the row sizes agree (e.g. SkillData includes costs).
fn fields(name: &str, n: usize) -> &'static [(usize, usize, usize, usize)] {
    match (name, n) {
        ("ConfigTable", 0) => &[
            (30, 12, 30, 10),
            (42, 12, 40, 10),
            (54, 12, 50, 10),
            (66, 12, 60, 10),
            (78, 12, 70, 10),
        ],
        ("ConfigTable", 1) => &[(0, 68, 0, 68)],
        ("PartyPanelHelp", 0) => &[(1, 90, 1, 82)],
        ("SortMenuTable", 0) => &[(2, 22, 2, 18), (24, 80, 20, 80)],
        ("CampComTable", 0) => &[(4, 82, 4, 82)],
        ("ResultMsgFileName", 1) => &[(0, 80, 0, 80)],
        ("CampCecSample", 0) => &[(14, 32, 14, 32)],
        ("SkillName", 0) => &[(2, 30, 2, 22)],
        ("CampCecTable", 0) => &[(0, 32, 0, 32)],
        ("QuestData" | "SubQuestData", 0) => &[(8, 56, 8, 32), (64, 52, 40, 32), (116, 56, 72, 40)],
        ("SubQuestData", 1) => &[(0, 64, 0, 64)],
        ("QuestUITable", 0) => &[(1, 94, 1, 62)],
        ("MapNextPointTable", 0) => &[(8, 36, 8, 32)],
        ("MapSystemTable", 2) => &[(0, 32, 0, 32)],
        ("MapYukaTable", 2) => &[(0, 32, 0, 24)],
        ("PartnerTopicTable", 0) => &[(4, 44, 4, 24)],
        ("PartnerInfoTable", 1) => &[(36, 64, 36, 64)],
        ("HunterDataTable", 0) => &[(16, 38, 16, 38), (54, 40, 54, 32)],
        ("ItemTable", 0..=4 | 6)
        | ("GauntletAppTable" | "NpcData" | "ms_search_Table", 0)
        | ("NKMSortIndex", 1) => &[(0, 32, 0, 32)],
        ("NKMSortIndex", 0) => &[(0, 16, 0, 16), (16, 16, 16, 16)],
        ("BattleComTable", 0 | 1) => &[(3, 80, 3, 80)],
        ("BattleComTable", 2) => &[(1, 18, 1, 18), (19, 80, 19, 80)],
        ("BibleCalcTable", 4) | ("SearchTable", 2) => &[(1, 82, 1, 82)],
        ("SearchTable", 0) => &[(8, 60, 8, 60), (68, 80, 68, 80)],
        ("SearchTable", 1) => &[(8, 52, 8, 52)],
        ("GauntletAppHelpMessage", 0) => &[(2, 92, 2, 92)],
        ("PlayLogTable", 0) => &[(2, 52, 2, 52), (55, 8, 55, 8)],
        ("HowToTable", 0) => &[(4, 60, 4, 60)],
        ("clearSave", 0) => &[(0, 80, 0, 82)],
        ("MikadoTable", 0) => &[(2, 30, 2, 30)],
        ("MikadoTable", _) => &[(0, 32, 0, 32), (128, 80, 128, 80)],
        ("NpcRoomTable", 0) => &[(2, 32, 2, 32)],
        ("NpcRoomTable", 1) => &[(38, 24, 38, 24)],
        ("NpcHaichiTable", 0) => &[(0, 40, 0, 40)],
        ("QcName", _) => &[(0, 64, 0, 64)],
        ("SaveLoadUITable", 0) => &[
            (0, 20, 0, 20),
            (20, 64, 20, 64),
            (84, 20, 84, 20),
            (104, 64, 104, 64),
        ],
        ("ShopTable", 0) => &[(0, 64, 0, 64), (64, 64, 64, 64)],
        ("ShopTable", 1) => &[(0, 40, 0, 40), (40, 64, 40, 64), (108, 32, 108, 32)],
        ("status", 0) => &[(0, 16, 0, 16)],
        ("TitleTable", _) => &[(0, 20, 0, 20), (20, 80, 20, 80)],
        _ => &[],
    }
}

fn section(d: &[u8], n: usize) -> (usize, usize, usize) {
    let p = word(d, 4) as usize + word(d, 12 + 4 * n) as usize;
    let size = word(d, p + 4) as usize;
    let stride = word(d, p + 8) as usize;
    let stride = if stride == 0 { size.max(1) } else { stride };
    (p + 16, stride, size / stride)
}

fn table(path: &str, usa: &[u8], jp: &[u8]) -> Vec<u8> {
    let mut out = usa.to_vec();
    let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
    for n in 0..word(usa, 8) as usize {
        let (a, x, count) = section(usa, n);
        let (b, y, rows) = section(jp, n);
        if count != rows {
            continue;
        }
        for i in 0..count {
            let schema = match (name, n, x, y) {
                ("NKMSortIndex", 0, 50, 50) => &[(2, 16, 2, 16), (18, 16, 18, 16)][..],
                ("NKMSortIndex", 1, 40, 40) => &[(2, 32, 2, 32)][..],
                _ => fields(name, n),
            };
            for &(off, len, from, cap) in schema {
                if off + len > x || from + cap > y {
                    continue;
                }
                let start = a + i * x + off;
                let source = b + i * y + from;
                let target = &mut out[start..start + len];
                let data = &jp[source..source + cap];
                let Some(end) = data.iter().position(|&c| c == 0) else {
                    continue;
                };
                let Some(old) = target.iter().position(|&c| c == 0) else {
                    continue;
                };
                if end == 0
                    || old == 0
                    || end >= len
                    || target[old..end.max(old)].iter().any(|&x| x != 0)
                {
                    continue;
                }
                let (_, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&data[..end]);
                if bad || data[..end].iter().any(|&v| v < 32 && v != 10 && v != 13) {
                    continue;
                }
                target[..old].fill(0);
                target[..end].copy_from_slice(&data[..end]);
            }
        }
    }
    out
}

fn layout(data: &[u8]) -> Option<[u8; 16]> {
    let raw;
    let d = if data.first() == Some(&17) {
        raw = crate::map::decompress(data)?;
        &raw[..]
    } else {
        data
    };
    (d.get(..4)? == b"STEX").then(|| d.get(12..28)?.try_into().ok())?
}

pub fn convert(path: &str, usa: &[u8], jp: &[u8]) -> Option<Vec<u8>> {
    if path.ends_with(".mbm") || path.ends_with(".mbm2") {
        return Some(mbm(usa, jp, path.ends_with(".mbm2")));
    }
    if path.ends_with(".tbb") {
        return Some(table(path, usa, jp));
    }
    if path.ends_with(".bcfnt") || compatible_texture(usa, jp) {
        return Some(jp.to_vec());
    }
    None
}

pub(super) fn same_table_layout(old: &[u8], new: &[u8]) -> bool {
    if !old.starts_with(b"TBCR") || old.len() < 12 || new.len() != old.len() {
        return false;
    }
    let start = word(old, 4) as usize;
    let count = word(old, 8) as usize;
    if start < 12 + count * 4 || start > old.len() || old[..start] != new[..start] {
        return false;
    }
    (0..count).all(|i| {
        let p = start + word(old, 12 + i * 4) as usize;
        p + 16 <= old.len() && old[p..p + 16] == new[p..p + 16]
    })
}
pub(super) fn compatible_texture(a: &[u8], b: &[u8]) -> bool {
    layout(a).is_some_and(|l| Some(l) == layout(b))
}
