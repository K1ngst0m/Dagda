//! Repacketize the verified FINAL stereo track into the USA movie.
//! Keep video (including subtitles), timing, seek offsets and file size intact.
use std::ops::Range;

struct Bits<'a>(&'a [u8], usize);

impl Bits<'_> {
    fn read(&mut self, n: usize) -> Option<usize> {
        let mut value = 0;
        for _ in 0..n {
            value = (value << 1) | ((self.0.get(self.1 / 8)? >> (7 - self.1 % 8)) & 1) as usize;
            self.1 += 1;
        }
        Some(value)
    }

    fn width(&mut self) -> Option<usize> {
        (1..=32).find(|_| self.read(1) == Some(1))
    }
}

// These revisions use fixed USA blocks and compact Japanese blocks.
// A packet can be split across blocks with other streams in between.
fn packets(file: &[u8], audio: usize) -> Option<Vec<Vec<Range<usize>>>> {
    let mut out = Vec::new();
    let mut parts = Vec::new();
    let (mut p, mut size) = (0, 0);
    while p < file.len() {
        let start = p;
        if file[p..].starts_with(b"L2") {
            size = u16::from_be_bytes(file.get(p + 12..p + 14)?.try_into().ok()?) as usize + 1;
            p += 14;
            loop {
                let kind = *file.get(p)?;
                let len = *file.get(p + 1)?;
                if len >= 128 {
                    return None;
                }
                p += 2 + len as usize;
                if kind == 0 {
                    break;
                }
            }
        }
        let limit = start + size;
        let flags = *file.get(p)?;
        p += 1 + (flags & 2) as usize;
        if p > limit {
            return None;
        }
        while p < limit && *file.get(p)? != 0 {
            let mut bits = Bits(file, p * 8);
            let width = bits.width()?;
            let id = bits.read(width)?;
            let end = bits.read(1)? != 0;
            if end {
                bits.1 += bits.width()? + 1;
                bits.1 += 2 * bits.width()? + 26;
            }
            let len = bits.read(13)? + 1;
            p = bits.1.div_ceil(8);
            if p + len > limit || p + len > file.len() {
                return None;
            }
            if id == audio {
                parts.push(p..p + len);
                if end {
                    out.push(std::mem::take(&mut parts));
                }
            }
            p += len;
        }
        p = if flags & 1 != 0 && p < limit {
            p + 1
        } else {
            limit
        };
    }
    (!out.is_empty() && parts.is_empty()).then_some(out)
}

// Carry the IMA decoder state to each new packet boundary. The guest
// rounds the three contributions separately. No samples are re-encoded.
fn advance(state: &mut [u8], codes: &[u8]) -> Option<()> {
    const STEP: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
        66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
        408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878,
        2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845,
        8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086,
        29794, 32767,
    ];
    let mut index = u16::from_le_bytes([state[0], state[1]]) as i32;
    let mut sample = i16::from_le_bytes([state[2], state[3]]);
    for &byte in codes {
        for code in [byte & 15, byte >> 4] {
            let step = *STEP.get(index as usize)?;
            let diff = (step >> 3)
                + (code & 1) as i32 * (step >> 2)
                + ((code >> 1) & 1) as i32 * (step >> 1)
                + ((code >> 2) & 1) as i32 * step;
            sample =
                (sample as i32 + if code < 8 { diff } else { -diff }).clamp(-32768, 32767) as i16;
            index = (index + [-1, -1, -1, -1, 2, 4, 6, 8][(code & 7) as usize]).clamp(0, 88);
        }
    }
    state[..2].copy_from_slice(&(index as u16).to_le_bytes());
    state[2..].copy_from_slice(&sample.to_le_bytes());
    Some(())
}

pub(super) fn combine(mut usa: Vec<u8>, jp: &[u8]) -> Option<Vec<u8>> {
    let mut codes = Vec::new();
    let mut headers = Vec::new();
    let mut state = [0; 8];
    for parts in packets(jp, 1)? {
        let packet: Vec<_> = parts
            .into_iter()
            .flat_map(|r| jp[r].iter().copied())
            .collect();
        if packet.len() % 256 != 8 || state != packet[..8] {
            return None;
        }
        for block in packet[8..].chunks_exact(256) {
            headers.push(state);
            codes.extend_from_slice(block);
            advance(&mut state[..4], &block[..128])?;
            advance(&mut state[4..], &block[128..])?;
        }
    }
    let mut offset = 0;
    for parts in packets(&usa, 2)? {
        let len: usize = parts.iter().map(Range::len).sum();
        if len % 256 != 8 {
            return None;
        }
        // Pad the shorter FINAL ending (especially cut_anim004) at the tail only.
        let mut packet = Vec::with_capacity(len);
        packet.extend_from_slice(headers.get(offset / 256).unwrap_or(&[0; 8]));
        let end = offset + len - 8;
        if offset < codes.len() {
            packet.extend_from_slice(&codes[offset..end.min(codes.len())]);
        }
        packet.resize(len, 0);
        offset = end;
        let mut src = &packet[..];
        for r in parts {
            let (part, rest) = src.split_at(r.len());
            usa[r].copy_from_slice(part);
            src = rest;
        }
    }
    (offset >= codes.len()).then_some(usa)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One L2 block, one descriptor terminator, then complete audio packets.
    fn fixture(stream: &str, counts: &[usize], code: u8) -> Vec<u8> {
        let mut file = vec![0; 17];
        file[..2].copy_from_slice(b"L2");
        for count in counts {
            let bits = format!("{stream}11001{:028b}{:013b}", 0, 7 + count * 256);
            let padded = format!("{bits:0<width$}", width = bits.len().div_ceil(8) * 8);
            for byte in padded.as_bytes().chunks_exact(8) {
                file.push(u8::from_str_radix(std::str::from_utf8(byte).unwrap(), 2).unwrap());
            }
            file.extend([0; 8]);
            file.resize(file.len() + count * 256, code);
        }
        let size = file.len() as u16 - 1;
        file[12..14].copy_from_slice(&size.to_be_bytes());
        file
    }

    #[test]
    fn split_stereo_packet_then_pad_shorter_movie() {
        let jp = fixture("11", &[2], 0x11);
        let usa = fixture("0110", &[1, 1, 1], 0xff);
        let mixed = combine(usa.clone(), &jp).unwrap();
        assert_eq!(mixed.len(), usa.len());
        let ranges = packets(&mixed, 2).unwrap();
        let second = &mixed[ranges[1][0].clone()];
        assert_eq!(&second[..8], &[0, 0, 0, 1, 0, 0, 0, 1]);
        assert_eq!(&second[8..], &[0x11; 256]);
        assert_eq!(&mixed[ranges[2][0].clone()], &[0; 264]);
        assert!(combine(fixture("0110", &[1], 0), &jp).is_none());
        assert!(combine(usa, &jp[..jp.len() - 1]).is_none());
    }
}
