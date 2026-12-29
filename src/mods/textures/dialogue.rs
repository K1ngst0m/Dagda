//! The two volumes of SMTIVAHD split the English name and dialogue
//! sheets. The font grids match, but the character order does not.
use zakuro_gpu::pack::{DialogueSheet, Pack, Picture};

const NAMES: u64 = 0x329A_B6F3_C8A0_5953;
const PUNCTUATION: u64 = 0x199C_3A6A_BD88_63F1;
const PREFIX: u64 = 0x71B5_988C_6C5B_B384;
const BODY: u64 = 0xD1C9_4625_8B1C_2E01;

const MARKS: &[(u32, u8)] = &[
    (56, b','),
    (57, b'.'),
    (59, b':'),
    (60, b';'),
    (61, b'?'),
    (62, b'!'),
    (68, b'^'),
    (83, b'/'),
    (84, b'\\'),
    (90, b'\''),
    (92, b'"'),
    (93, b'('),
    (94, b')'),
    (97, b'['),
    (98, b']'),
    (99, b'{'),
    (100, b'}'),
    (101, b'<'),
    (102, b'>'),
];

const fn sheet(hash: u64, ascii: fn(u32) -> Option<u8>) -> DialogueSheet {
    DialogueSheet {
        hash,
        size: (256, 128),
        pitch: (17, 18),
        speaker_line: None,
        ascii,
    }
}

// Cell order differs from the name sheet. The last page before B..Z
// supplies the digits and A. The rest of these pages include kana.
pub(crate) const SHEETS: &[DialogueSheet] = &[
    // The in-scene speaker strip uses the small 16×17 font, not the
    // ASCII sheet that supplies missing letters to the dialogue body.
    DialogueSheet {
        hash: 0xA598_428C_B5C3_BBDF,
        size: (512, 256),
        pitch: (16, 17),
        speaker_line: Some(175),
        ascii: |i| match i {
            314..=339 => Some(b'A' + (i - 314) as u8),
            340..=365 => Some(b'a' + (i - 340) as u8),
            _ => None,
        },
    },
    sheet(BODY, |i| match i {
        0..=24 => Some(b'B' + i as u8),
        25..=50 => Some(b'a' + (i - 25) as u8),
        _ => None,
    }),
    sheet(PREFIX, |i| match i {
        94..=103 => Some(b'0' + (i - 94) as u8),
        104 => Some(b'A'),
        _ => None,
    }),
    sheet(PUNCTUATION, |i| {
        MARKS.iter().find(|m| m.0 == i).map(|m| m.1)
    }),
];

pub(crate) fn complete(pack: &mut Pack) {
    if mido::support::diagnostics::enabled() {
        mido::support::diagnostics::facts(&[
            ("dialogue_body_indexed", pack.indexed_sheet(BODY) as u64),
            ("dialogue_prefix_indexed", pack.indexed_sheet(PREFIX) as u64),
            (
                "dialogue_marks_indexed",
                pack.indexed_sheet(PUNCTUATION) as u64,
            ),
            ("dialogue_donor_indexed", pack.indexed_sheet(NAMES) as u64),
            (
                "dialogue_speaker_indexed",
                pack.indexed_sheet(SHEETS[0].hash) as u64,
            ),
        ]);
    }
    // The A and digits immediately preceding the body occupy a separate
    // sheet. Only transfer their matching cells when that sheet is absent.
    pack.derive_atlas(PREFIX, NAMES, (256, 128), prefix);
    pack.derive_atlas(PUNCTUATION, NAMES, (256, 128), |out, src| {
        // The other cells are kana and full-width symbols. Keep them
        // untouched even when an ASCII symbol looks similar.
        for &(dst, ascii) in MARKS {
            cell(out, src, (ascii - b' ') as usize, dst as usize);
        }
    });
    pack.derive_atlas(BODY, NAMES, (256, 128), |out, src| latin(out, src, true));
    pack.derive_atlas(NAMES, BODY, (256, 128), |out, src| latin(out, src, false));
}

fn prefix(out: &mut [u8], src: &Picture) {
    for digit in 0..10 {
        cell(out, src, usize::from(b'0' - b' ') + digit, 94 + digit);
    }
    cell(out, src, usize::from(b'A' - b' '), 104);
}

fn latin(out: &mut [u8], src: &Picture, to_body: bool) {
    // The preceding page contains A. Only B..Z and a..z are shared.
    // The name sheet starts at space and has six symbols after Z.
    for body in 0..51 {
        let name = body + if body < 25 { 34 } else { 40 };
        let (from, to) = if to_body { (name, body) } else { (body, name) };
        cell(out, src, from, to);
    }
}

fn cell(out: &mut [u8], src: &Picture, from: usize, to: usize) {
    let scale = src.width as usize / 256;
    let stride = src.width as usize * 4;
    let (width, height) = (17 * scale * 4, 18 * scale);
    let start = |cell: usize| cell / 15 * height * stride + cell % 15 * width;
    for row in 0..height {
        let a = start(from) + row * stride;
        let b = start(to) + row * stride;
        out[b..b + width].copy_from_slice(&src.texels[a..a + width]);
    }
}

#[test]
fn two_font_orders_share_only_matching_letters() {
    let page = |value| Picture {
        texels: vec![value; 256 * 128 * 4],
        width: 256,
        height: 128,
        levels: vec![],
    };
    let mut src = page(0);
    let mut out = page(255);
    let at = |i: usize| (i / 15 * 18 * 256 + i % 15 * 17) * 4;
    for i in 0..105 {
        src.texels[at(i)] = i as u8;
    }
    latin(&mut out.texels, &src, true);
    for (i, want) in [(0, 34), (24, 58), (25, 65), (50, 90), (51, 255)] {
        assert_eq!(out.texels[at(i)], want);
    }
    let mut first = page(253);
    prefix(&mut first.texels, &src);
    for (i, want) in [(0, 253), (93, 253), (94, 16), (103, 25), (104, 33)] {
        assert_eq!(first.texels[at(i)], want);
    }
    let mut back = page(254);
    latin(&mut back.texels, &out, false);
    for (i, want) in [
        (33, 254),
        (34, 34),
        (59, 254),
        (65, 65),
        (90, 90),
        (91, 254),
    ] {
        assert_eq!(back.texels[at(i)], want);
    }
}
