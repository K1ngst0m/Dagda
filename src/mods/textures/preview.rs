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
    if !((512 << 10)..=(4 << 20)).contains(&data.len())
        || !matches!(&data[..4], b"STEX" | b"ACMP" | b"BCH\0")
        || (data.starts_with(b"STEX") && word(data, 28) <= 512 << 10)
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
            pack.preview_file(&ids);
        }
        PENDING.fetch_sub(1, Ordering::Relaxed);
    });
}

fn scan(bytes: &[u8], mut visit: impl FnMut(TextureFormat, u32, u32, &[u8])) -> Option<()> {
    use zakuro_fs::lz77;
    let decoded;
    let b = if bytes.starts_with(b"ACMP") {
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
