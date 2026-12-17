//! Lossless MSG2 editing. Keep the original directory order, unknown words,
//! unmodified message bodies and padding. Text edits never replace commands.
use crate::{game::word, Result};
use encoding_rs::SHIFT_JIS;

fn encode(codec: &super::charset::Codec, s: &str) -> Result<Vec<u8>> {
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err("Expected non-empty printable text".into());
    }
    let wide = super::charset::nfc(s)
        .chars()
        .map(|c| match c {
            ' ' => Ok('\u{3000}'),
            '!'..='~' => Ok(char::from_u32(c as u32 + 0xfee0).unwrap()),
            c => codec.checked_alias(c),
        })
        .collect::<Result<String>>()?;
    let (bytes, _, bad) = SHIFT_JIS.encode(&wide);
    if bad || bytes.len() % 2 != 0 || bytes.chunks_exact(2).any(|c| c[0] >= 0xf8 || c[0] < 0x81) {
        return Err(format!("Text is outside this game's two-byte character set: {s:?}").into());
    }
    Ok(bytes.into_owned())
}

// The count excludes vacant IDs. Scanning count consecutive slots leaves
// stale offsets after the first hole (e.g. map/m037 has 33 live IDs in 65 slots).
pub(crate) fn directory(src: &[u8]) -> Result<(usize, usize)> {
    if src.len() < 32 || &src[4..8] != b"MSG2" {
        return Err("Missing MSG2 header".into());
    }
    let head = word(src, 20) as usize;
    let mut remaining = word(src, 16);
    let mut p = head;
    let mut first = src.len();
    let mut cursor = 0;
    if head < 32 || head > first {
        return Err("Invalid MSG2 directory".into());
    }
    while remaining > 0 {
        if p + 16 > first {
            return Err("Missing MSG2 entries".into());
        }
        let size = word(src, p + 4) as usize;
        if size != 0 {
            let pos = word(src, p + 8) as usize;
            if pos < p + 16 || pos < cursor || pos + size > src.len() || size % 2 != 0 {
                return Err("Invalid MSG2 span".into());
            }
            first = first.min(pos);
            cursor = pos + size;
            remaining -= 1;
        }
        p += 16;
    }
    Ok((head, p))
}

pub fn patch(
    codec: &super::charset::Codec,
    src: &[u8],
    id: u32,
    from: &str,
    to: &str,
) -> Result<Vec<u8>> {
    let needle = encode(&Default::default(), from)?;
    let replacement = encode(codec, to)?;
    let (head, end) = directory(src)?;
    let n = (end - head) / 16;
    let mut out = src[..end].to_vec();
    let mut cursor = end;
    let mut done = false;
    for k in 0..n {
        let at = head + 16 * k;
        let size = word(src, at + 4) as usize;
        if size == 0 {
            continue;
        }
        let pos = word(src, at + 8) as usize;
        if pos < cursor || pos + size > src.len() {
            return Err("Invalid message span".into());
        }
        out.extend_from_slice(&src[cursor..pos]);
        let start = out.len();
        let body = &src[pos..pos + size];
        if word(src, at) == id {
            if done {
                return Err("Ambiguous message id".into());
            }
            let mut hits = body
                .windows(needle.len())
                .enumerate()
                .filter(|(i, v)| i % 2 == 0 && *v == needle);
            let (off, _) = hits
                .next()
                .ok_or_else(|| format!("Source text not found in MSG2 id {id}"))?;
            if hits.next().is_some() {
                return Err("Ambiguous translation, include more of the line".into());
            }
            out.extend_from_slice(&body[..off]);
            out.extend_from_slice(&replacement);
            out.extend_from_slice(&body[off + needle.len()..]);
            done = true;
        } else {
            out.extend_from_slice(body);
        }
        let len = u32::try_from(out.len() - start)?;
        out[at + 4..at + 8].copy_from_slice(&len.to_le_bytes());
        out[at + 8..at + 12].copy_from_slice(&u32::try_from(start)?.to_le_bytes());
        cursor = pos + size;
    }
    if !done {
        return Err(format!("Missing message id {id}").into());
    }
    out.extend_from_slice(&src[cursor..]);
    let size = u32::try_from(
        (out.len() + word(src, 12) as usize)
            .checked_sub(src.len())
            .ok_or("Invalid MSG2 size")?,
    )?;
    out[12..16].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resizing_keeps_control_sequence_and_updates_next_offset() {
        let mut msg = vec![0; 64];
        msg[4..8].copy_from_slice(b"MSG2");
        for (o, v) in [
            (12, 80u32),
            (16, 2),
            (20, 32),
            (32, 9),
            (36, 10),
            (40, 64),
            (48, 10),
            (52, 6),
            (56, 74),
        ] {
            msg[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        msg.extend(encode(&Default::default(), "OK").unwrap());
        msg.extend([0xf8, 0x7d, 0, 0, 255, 255]);
        msg.extend(encode(&Default::default(), "NO").unwrap());
        msg.extend([255, 255]);
        let after = patch(&Default::default(), &msg, 9, "OK", "Yes").unwrap();
        assert_eq!(word(&after, 56), 76);
        assert_eq!(&msg[68..], &after[70..]);
        assert_eq!(
            patch(&Default::default(), &after, 9, "Yes", "OK").unwrap(),
            msg
        );
        assert!(patch(&Default::default(), &msg, 9, "No", "Yes").is_err());
    }
}

#[test]
fn holes_do_not_hide_offsets_after_the_declared_count() {
    let mut d = vec![0; 80];
    d[4..8].copy_from_slice(b"MSG2");
    for (at, value) in [
        (12, 72u32),
        (16, 2),
        (20, 32),
        (36, 4),
        (40, 80),
        (64, 2),
        (68, 4),
        (72, 84),
    ] {
        d[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    let codec = Default::default();
    d.extend(encode(&codec, "OK").unwrap());
    d.extend(encode(&codec, "NO").unwrap());
    let result = patch(&codec, &d, 0, "OK", "Yes").unwrap();
    assert_eq!(word(&result, 72), 86);
    assert_eq!(word(&result, 12), 74);
    assert_eq!(result[86..], d[84..]);
}

#[test]
fn rejects_reassigned_kanji_and_combines_accented_glyphs() {
    let codec = super::charset::Codec::new("载é").unwrap();
    assert!(encode(&codec, "亜").is_err());
    assert_eq!(
        encode(&codec, "e\u{301}").unwrap(),
        encode(&codec, "é").unwrap()
    );
    let codec = super::charset::Codec::new("载亜").unwrap();
    assert_eq!(encode(&codec, "亜").unwrap(), [0x88, 0xa0]);
}
