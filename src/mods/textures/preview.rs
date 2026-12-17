//! Predict replacements during the guest's media wait. No speculative read
//! modifies guest memory, counts as a draw or changes texture selection.
use crate::game::word;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use zakuro_gpu::{pack::Pack, texture::TextureFormat};

pub(crate) fn preview(pack: &Arc<Pack>, data: &[u8]) {
    // Only large media reads give us enough lead time to decode and
    // stage a scene. Smaller, often unrelated UI sheets read in bulk
    // during boot can otherwise evict the title and load screens.
    static PENDING: AtomicUsize = AtomicUsize::new(0);
    // Conversation backgrounds and portraits arrive as whole LZ11
    // streams. A compressed 512x512 ETC1 background can be much smaller
    // than its high resolution replacement.
    let compressed = lz11_texture(data).is_some();
    if data.len() > 4 << 20
        || !(compressed
            || (data.len() >= 128 << 10 && data.starts_with(b"ABCH"))
            || (data.len() >= 512 << 10 && matches!(&data[..4], b"ACMP" | b"BCH\0"))
            || (data.len() >= 128 && data.starts_with(b"STEX") && word(data, 28) > 512 << 10))
        || PENDING
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < 4).then_some(n + 1)
            })
            .is_err()
    {
        return;
    }
    let bytes = data.to_vec();
    let pack = Arc::downgrade(pack);
    rayon::spawn_fifo(move || {
        if let Some(pack) = pack.upgrade() {
            let mut ids = Vec::new();
            scan(&bytes, |fmt, w, h, pixels| {
                if let Some(id) = pack.predict(pixels, fmt, w, h) {
                    ids.push(id);
                }
            });
            if compressed && !ids.is_empty() {
                // Conversation layers arrive together. Their common font
                // and backing can have been evicted by a party preview.
                // Keep the actual sheet first if room is limited.
                let mikado = ids.contains(&super::MIKADO_INTERIOR);
                ids.extend([0x71B5988C6C5BB384, 0xFA087B54112D604D]);
                if mikado {
                    // Only after the interior is read, prepare both speakers
                    // and their alternate expressions. The first portrait
                    // can be drawn a single tick after its own media read.
                    ids.extend([
                        0x5A71D10133EE3B96,
                        0x886928D7AFD54359,
                        0x24B76D6E7B7CC36B,
                        0x61BC06DEA12D9BCB,
                    ]);
                }
                pack.preview_layer(&ids);
            } else {
                pack.preview_file(&ids);
            }
        }
        PENDING.fetch_sub(1, Ordering::Relaxed);
    });
}

fn lz11_texture(data: &[u8]) -> Option<usize> {
    if data.first() != Some(&0x11) || data.get(5..9)? != b"STEX" {
        return None;
    }
    let size = (word(data, 0) >> 8) as usize;
    (128..=8 << 20).contains(&size).then_some(size)
}

// The forward LZ11 stream uses up to three length encodings and permits
// overlapping copies. Reject partial reads before offering any pixels.
fn unpack_lz11(bytes: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut input = bytes.get(4..)?.iter().copied();
    let mut output = Vec::with_capacity(size);
    while output.len() < size {
        let flags = input.next()?;
        for bit in (0..8).rev() {
            if output.len() == size {
                break;
            }
            let first = input.next()?;
            if flags & (1 << bit) == 0 {
                output.push(first);
                continue;
            }
            let mut pair = usize::from(u16::from_be_bytes([first, input.next()?]));
            let length = match pair >> 12 {
                0 => {
                    pair = pair << 8 | usize::from(input.next()?);
                    (pair >> 12) + 17
                }
                1 => {
                    let extra = u16::from_be_bytes([input.next()?, input.next()?]);
                    pair = (pair & 4095) << 16 | usize::from(extra);
                    (pair >> 12) + 273
                }
                n => n + 1,
            };
            let at = output.len().checked_sub((pair & 4095) + 1)?;
            if length > size - output.len() {
                return None;
            }
            for pos in at..at + length {
                output.push(output[pos]);
            }
        }
    }
    Some(output)
}

fn scan(bytes: &[u8], mut visit: impl FnMut(TextureFormat, u32, u32, &[u8])) -> Option<()> {
    use zakuro_fs::lz77;
    let decoded;
    let b = if let Some(size) = lz11_texture(bytes) {
        decoded = unpack_lz11(bytes, size)?;
        &decoded
    } else if bytes.starts_with(b"ACMP") {
        let stream = bytes.get(32..)?;
        let size = lz77::decompressed_size(stream).ok()?;
        if size > 8 << 20 || word(bytes, 16) as usize != size || word(bytes, 8) != 32 {
            return None;
        }
        decoded = lz77::decompress(stream).ok()?;
        &decoded
    } else {
        bytes
    };
    // A map background can contain several full-screen layers under
    // a model header. BCH section offsets are relative to the inner file.
    let b = if b.starts_with(b"ABCH") {
        if b.len() < 256 || word(b, 4) as usize != b.len() {
            return None;
        }
        b.get(256..)?
    } else {
        b
    };
    if b.starts_with(b"STEX") {
        if let Some((fmt, w, h, pixels)) = crate::ui::assets::texture(b) {
            visit(fmt, w, h, pixels);
        }
        return Some(());
    }

    // BCH v0x22 stores unit 0 dimensions, LOD, byte offset into the raw
    // section and format as four PICA writes before relocation.
    if !b.starts_with(b"BCH\0\x22") || b.len() < 68 {
        return None;
    }
    let section = |i: usize| {
        let start = word(b, 8 + 4 * i) as usize;
        b.get(start..start + word(b, 32 + 4 * i) as usize)
    };
    let commands = section(2)?;
    let raw = section(3)?;
    let mut budget = 4 << 20;
    for c in commands.windows(32).step_by(8).take(32768) {
        if word(c, 4) != 0xf0082
            || word(c, 12) != 0x40084
            || word(c, 20) != 0xf0085
            || word(c, 28) != 0xf008e
        {
            continue;
        }
        let size = word(c, 0);
        let (w, h) = (size >> 16, size & 65535);
        let fmt = TextureFormat::from_raw(word(c, 24));
        if ![w, h]
            .iter()
            .all(|x| (8..=1024).contains(x) && x.is_power_of_two())
            || matches!(fmt, TextureFormat::Unknown(_))
            || w * h < 16384
        {
            continue;
        }
        let len = (w * h * fmt.bits_per_pixel() / 8) as usize;
        let offset = word(c, 16) as usize;
        if let Some(pixels) = raw.get(offset..offset + len) {
            if w * h > budget {
                break;
            }
            budget -= w * h;
            visit(fmt, w, h, pixels);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lz11_copies_overlap_and_respect_the_declared_size() {
        // One literal followed by lengths 3, 17 and 273 at distance one.
        let stream = [17, 38, 1, 0, 0x70, 7, 0x20, 0, 0, 0, 0, 0x10, 0, 0, 0];
        assert_eq!(unpack_lz11(&stream, 294).unwrap(), vec![7; 294]);
        assert!(unpack_lz11(&stream, 293).is_none());
        assert!(unpack_lz11(&stream[..14], 294).is_none());
        assert!(unpack_lz11(&[17, 3, 0, 0, 128, 0x20, 0], 3).is_none());
    }

    #[test]
    fn bch_offsets_are_relative_to_the_raw_section() {
        let mut b = vec![0; 256 + 8192];
        b[..5].copy_from_slice(b"BCH\0\x22");
        for (off, v) in [
            (16, 80u32),
            (40, 32),
            (20, 128),
            (44, 8320),
            (80, 0x0080_0080),
            (84, 0xf0082),
            (92, 0x40084),
            (96, 128),
            (100, 0xf0085),
            (104, 12),
            (108, 0xf008e),
        ] {
            b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[256] = 123;
        let mut found = vec![];
        scan(&b, |fmt, w, h, p| found.push((fmt, w, h, p[0], p.len())));
        assert_eq!(found, [(TextureFormat::Etc1, 128, 128, 123, 8192)]);
        let mut wrapper = vec![0u8; 256];
        wrapper[..4].copy_from_slice(b"ABCH");
        wrapper[4..8].copy_from_slice(&(256 + b.len() as u32).to_le_bytes());
        wrapper.extend_from_slice(&b);
        let mut wrapped = vec![];
        scan(&wrapper, |fmt, w, h, p| {
            wrapped.push((fmt, w, h, p[0], p.len()))
        });
        assert_eq!(wrapped, found);
        wrapper.pop();
        scan(&wrapper, |_, _, _, _| panic!("truncated wrapper"));
        for len in [0, 4, 40, 68, 110, 256, b.len() - 1] {
            scan(&b[..len], |_, _, _, _| panic!("truncated texture"));
        }
        b[96..100].fill(255);
        scan(&b, |_, _, _, _| panic!("invalid raw offset"));
    }

    #[test]
    fn skip_invalid_compressed_size_before_allocation() {
        let mut data = [0xff; 40];
        data[..4].copy_from_slice(b"ACMP");
        data[8..12].copy_from_slice(&32u32.to_le_bytes());
        assert_eq!(scan(&data, |_, _, _, _| unreachable!()), None);
    }
}
