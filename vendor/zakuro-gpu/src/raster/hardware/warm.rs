//! The driver cache cannot match a pipeline until its vertex module exists.
//! Save the PICA inputs from recent draws locally and repeat the ordinary
//! translation off the render thread. No SPIR-V is loaded from disk.
use super::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 64;
const MAGIC: &[u8] = b"ZKVTX001";
const STRIDE: usize = 4 * (PROGRAM_SIZE + DESCRIPTOR_SIZE + SEMANTICS + 2);

pub(super) struct Seed {
    code: Box<[u32; PROGRAM_SIZE]>,
    descriptors: Box<[u32; DESCRIPTOR_SIZE]>,
}

impl Seed {
    fn matches(&self, unit: &ShaderUnit) -> bool {
        self.code == unit.program && self.descriptors == unit.descriptors
    }

    pub(super) fn prepare(&self) -> Arc<Program> {
        let mut unit = ShaderUnit::default();
        unit.program.copy_from_slice(&*self.code);
        unit.descriptors.copy_from_slice(&*self.descriptors);
        unit.prepare();
        unit.prepared().unwrap()
    }
}

type Compiled = (Vec<u32>, String);

#[derive(Default)]
pub(super) struct Warm {
    file: Option<PathBuf>,
    recent: VecDeque<(ProgramKey, Arc<Seed>)>,
    ready: QuickMap<ProgramKey, Compiled>,
    dirty: bool,
    hits: usize,
}

impl Warm {
    pub(super) fn open(driver_cache: &Path, compiler: &mut Compiler) -> Self {
        let file = driver_cache.with_extension("pica");
        let mut cache = Self::default();
        if let Ok(reader) = std::fs::File::open(&file) {
            let mut data = Vec::new();
            let limit = MAGIC.len() + MAX_ENTRIES * STRIDE;
            if reader.take(limit as u64 + 1).read_to_end(&mut data).is_ok() {
                cache.decode(&data);
            }
        }
        cache.file = Some(file);
        for (key, seed) in &cache.recent {
            // Real draws and the initial fallback pipelines take priority.
            let _ = compiler.send(Job::Warm(*key, Arc::clone(seed)));
        }
        cache
    }

    fn decode(&mut self, data: &[u8]) {
        let Some(body) = data.strip_prefix(MAGIC) else {
            return;
        };
        if body.len() > MAX_ENTRIES * STRIDE || !body.len().is_multiple_of(STRIDE) {
            return;
        }
        for record in body.chunks_exact(STRIDE) {
            let mut words = record
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes);
            let entry = words.next().unwrap();
            let flags = match words.next().unwrap() {
                u32::MAX => None,
                value if value <= u16::MAX as u32 => Some(value as u16),
                _ => continue,
            };
            let semantics = std::array::from_fn(|_| words.next().unwrap());
            if entry as usize >= PROGRAM_SIZE
                || semantics
                    .iter()
                    .any(|&slot| slot >= 64 && slot != MISSING && slot != ZERO)
            {
                continue;
            }
            let mut unit = ShaderUnit::default();
            for dst in unit.program.iter_mut().chain(unit.descriptors.iter_mut()) {
                *dst = words.next().unwrap();
            }
            let key = (unit.fingerprint(), entry, semantics, flags);
            if !self.recent.iter().any(|(k, _)| k == &key) {
                self.recent.push_back((
                    key,
                    Arc::new(Seed {
                        code: unit.program,
                        descriptors: unit.descriptors,
                    }),
                ));
            }
        }
    }

    pub(super) fn completed(&mut self, key: ProgramKey, result: Compiled) {
        self.ready.insert(key, result);
    }

    // Called only on the first request for this variant. Confirm the
    // original program and operands, even when the fingerprint matches.
    pub(super) fn request(&mut self, key: ProgramKey, unit: &ShaderUnit) -> Option<Compiled> {
        self.file.as_ref()?;
        let compiled = self.ready.remove(&key);
        if let Some(index) = self.recent.iter().position(|(k, _)| k == &key) {
            let entry = self.recent.remove(index).unwrap();
            if entry.1.matches(unit) {
                self.recent.push_back(entry);
                self.hits += usize::from(compiled.is_some());
                return compiled;
            }
        }
        if self.recent.len() == MAX_ENTRIES {
            self.recent.pop_front();
        }
        self.recent.push_back((
            key,
            Arc::new(Seed {
                code: unit.program.clone(),
                descriptors: unit.descriptors.clone(),
            }),
        ));
        self.dirty = true;
        None
    }

    fn encode(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(MAGIC.len() + STRIDE * self.recent.len());
        data.extend_from_slice(MAGIC);
        for ((_, entry, semantics, flags), seed) in &self.recent {
            let header = [*entry, flags.map_or(u32::MAX, u32::from)];
            for word in header
                .iter()
                .chain(semantics)
                .chain(seed.code.iter())
                .chain(seed.descriptors.iter())
            {
                data.extend_from_slice(&word.to_le_bytes());
            }
        }
        data
    }

    pub(super) fn save(&self) {
        let Some(file) = &self.file else { return };
        log::debug!(target:"zakuro_gpu::pipelines", "used {} pretranslated vertex programs, keeping {} variants",self.hits,self.recent.len());
        if !self.dirty {
            return;
        }
        let temp = file.with_extension(format!("pica.{}.tmp", std::process::id()));
        let Ok(mut output) = std::fs::File::create_new(&temp) else {
            return;
        };
        let result = output.write_all(&self.encode());
        drop(output);
        if result.and_then(|_| std::fs::rename(&temp, file)).is_err() {
            let _ = std::fs::remove_file(&temp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active() -> Warm {
        Warm {
            file: Some("test.pica".into()),
            ..Default::default()
        }
    }

    #[test]
    fn vertex_cache_checks_program_operands_and_variant_before_use() {
        let mut unit = ShaderUnit::default();
        unit.program[21] = 0xfedcba98;
        unit.descriptors[7] = 0xa1b23050;
        let mut semantics = [0; SEMANTICS];
        semantics[1] = MISSING;
        semantics[3] = ZERO;
        for flags in [None, Some(0), Some(u16::MAX)] {
            let key = (unit.fingerprint(), 32, semantics, flags);
            let mut first = active();
            assert!(first.request(key, &unit).is_none());
            let data = first.encode();
            assert_eq!(data.len(), MAGIC.len() + STRIDE);
            let mut next = active();
            next.decode(&data);
            assert_eq!(data, next.encode());
            next.completed(key, (vec![0x12345678], "translated".into()));
            let mut different = key;
            different.1 += 1;
            assert!(next.request(different, &unit).is_none());
            assert_eq!(next.request(key, &unit).unwrap().0, [0x12345678]);
            for change_descriptor in [true, false] {
                let mut other = unit.for_draw();
                if change_descriptor {
                    other.descriptors[7] ^= 1;
                } else {
                    other.program[21] ^= 1;
                }
                let mut collision = active();
                collision.decode(&data);
                collision.completed(key, (Vec::new(), String::new()));
                assert!(collision.request(key, &other).is_none());
            }
        }
    }

    #[test]
    fn vertex_cache_ignores_truncated_oversized_and_unknown_records() {
        let unit = ShaderUnit::default();
        let mut known = active();
        for entry in 0..=MAX_ENTRIES {
            known.request(
                (unit.fingerprint(), entry as u32, [0; SEMANTICS], None),
                &unit,
            );
        }
        assert_eq!(known.recent.len(), MAX_ENTRIES);
        assert_eq!(known.recent[0].0.1, 1);
        let data = known.encode();
        let mut cache = active();
        cache.decode(&data[..data.len() - 1]);
        cache.decode(&[data.as_slice(), &data[MAGIC.len()..]].concat());
        cache.decode(&data[MAGIC.len()..]);
        for (offset, word) in [(0, PROGRAM_SIZE as u32), (4, 65536), (8, 64)] {
            let mut broken = data[..MAGIC.len() + STRIDE].to_vec();
            broken[MAGIC.len() + offset..MAGIC.len() + offset + 4]
                .copy_from_slice(&word.to_le_bytes());
            cache.decode(&broken);
        }
        assert!(cache.recent.is_empty());
    }
}
