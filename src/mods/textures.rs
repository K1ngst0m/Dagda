//! Managed packs use private, immutable copies. The user's loose texture folder
//! remains the fallback when no managed pack is active.
mod import;
mod preview;
pub(crate) use preview::preview;
#[cfg(test)]
mod tests;
use crate::{i18n as text, Result};
pub use import::{stage, Staged};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};
use zakuro_gpu::pack::{Pack, Rules};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Demons,
    Portraits,
    Backgrounds,
    Models,
    Fonts,
    Interface,
    Other,
}
impl Category {
    // Classify the nearest specific folder first (e.g. UI & Misc/Font).
    fn of(file: &Path) -> Self {
        for name in file.ancestors().skip(1).filter_map(Path::file_name) {
            return match name.to_string_lossy().to_ascii_lowercase().as_str() {
                "demons" | "demon artwork" | "demon conversation" => Self::Demons,
                "portraits" | "humans" | "character portraits" => Self::Portraits,
                "backgrounds" | "background" => Self::Backgrounds,
                "3d models textures" | "3d models" | "models" => Self::Models,
                "fonts" | "font" => Self::Fonts,
                "ui & misc" | "interface" | "ui" | "hud" => Self::Interface,
                _ => continue,
            };
        }
        Self::Other
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Demons => text::PACK_DEMONS,
            Self::Portraits => text::PACK_PORTRAITS,
            Self::Backgrounds => text::PACK_BACKGROUNDS,
            Self::Models => text::PACK_MODELS,
            Self::Fonts => text::PACK_FONTS,
            Self::Interface => text::PACK_UI,
            Self::Other => text::PACK_OTHER,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    directory: String,
    digest: String,
    pub bytes: u64,
    pub counts: BTreeMap<Category, usize>,
    pub disabled: BTreeSet<Category>,
    pub prewarm: bool,
    pub enabled: bool,
}
impl Entry {
    pub fn recommended(&mut self) {
        use Category::*;
        self.disabled.clear();
        // A renamed copy of the tested distribution can still be recognized.
        // Other packs should retain all categories, including their fonts.
        let hd = self.name.eq_ignore_ascii_case("SMTIVAHD")
            || [
                (Demons, 599),
                (Portraits, 409),
                (Backgrounds, 257),
                (Models, 8),
                (Fonts, 14),
                (Interface, 227),
            ]
            .iter()
            .all(|(k, n)| self.counts.get(k) == Some(n));
        if hd && self.counts.contains_key(&Backgrounds) {
            self.disabled.insert(Backgrounds);
        }
        self.prewarm = hd;
    }
    pub fn selected(&self) -> usize {
        self.counts
            .iter()
            .filter(|(k, _)| !self.disabled.contains(k))
            .map(|(_, n)| n)
            .sum()
    }
    fn open(&self, data: &Path) -> Option<Pack> {
        let directory = root(data).join(&self.directory);
        let rules = Rules {
            prewarm: self.prewarm,
            ..Default::default()
        };
        Pack::open_filtered(&directory, &rules, |p| {
            !self.disabled.contains(&Category::of(p))
        })
    }
}

fn root(data: &Path) -> PathBuf {
    data.join("texture-packs")
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub packs: Vec<Entry>,
}
impl Library {
    pub fn read(data: &Path) -> Result<Self> {
        let json = match fs::read(root(data).join("library.json")) {
            Ok(j) => j,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let lib: Self = serde_json::from_slice(&json)?;
        let mut seen = BTreeSet::new();
        for p in &lib.packs {
            if !p
                .directory
                .strip_prefix("pack-")
                .is_some_and(|n| n.len() == 16 && n.bytes().all(|c| c.is_ascii_alphanumeric()))
                || !seen.insert(p.directory.to_ascii_lowercase())
                || p.name.chars().any(char::is_control)
            {
                return Err("Invalid texture pack entry".into());
            }
        }
        Ok(lib)
    }
    pub fn activate(&mut self, index: usize) {
        for (i, entry) in self.packs.iter_mut().enumerate() {
            entry.enabled = i == index;
        }
    }
    pub fn existing(&self, pack: &Entry) -> Option<usize> {
        self.packs
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(&pack.name))
    }
    pub fn add(&mut self, mut pack: Entry, replace: Option<usize>) -> usize {
        if let Some(i) = replace {
            let old = &self.packs[i];
            pack.disabled.clone_from(&old.disabled);
            pack.prewarm = old.prewarm;
            pack.enabled = old.enabled;
            pack.name.clone_from(&old.name);
            self.packs[i] = pack;
            i
        } else {
            self.packs.push(pack);
            let index = self.packs.len() - 1;
            self.activate(index);
            index
        }
    }

    /// The game session lock serializes writers. Publish the new index before
    /// retiring a generation. No paths supplied by the player are deleted.
    pub fn commit(&self, data: &Path, previous: &Self, stage: Option<Staged>) -> Result<()> {
        if Self::read(data)? != *previous {
            return Err("Texture packs changed on disk. Reopen the menu.".into());
        }
        let base = root(data);
        let mut file = tempfile::NamedTempFile::new_in(&base)?;
        serde_json::to_writer_pretty(file.as_file_mut(), self)?;
        file.as_file().sync_all()?;
        file.persist(base.join("library.json"))?;
        if let Some(s) = stage {
            let _ = s.temp.keep();
        }
        for p in &previous.packs {
            if !self
                .packs
                .iter()
                .any(|current| current.directory == p.directory)
            {
                let dir = base.join(&p.directory);
                if !dir.is_symlink()
                    && fs::read_to_string(dir.join(".dagda")).ok().as_ref() == Some(&p.digest)
                {
                    if let Err(e) = fs::remove_dir_all(&dir) {
                        log::warn!("Could not remove old texture pack: {e}")
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn prepare(data: &Path, path: &Path) -> Result<()> {
    let _lock = crate::saves::Session::lock(data)?;
    let prev = Library::read(data)?;
    let mut last = 0;
    let st = stage(data, path, |n| {
        if n / 32 != last {
            last = n / 32;
            println!(
                "progress {:.3} Reading texture files ({n})",
                0.55 + 0.25 * n as f32 / (n + 800) as f32
            );
        }
        true
    })?;
    let mut next = prev.clone();
    let old = prev.existing(&st.entry);
    if old.is_some_and(|i| {
        prev.packs[i].digest == st.entry.digest
            && root(data).join(&prev.packs[i].directory).is_dir()
    }) {
        println!("Texture pack already installed. Keeping your choices.");
        return Ok(());
    }
    let i = next.add(st.entry.clone(), old);
    let pack = &next.packs[i];
    println!(
        "{}: {} selected / {} textures",
        pack.name,
        pack.selected(),
        pack.counts.values().sum::<usize>()
    );
    next.commit(data, &prev, Some(st))
}

// The field prompt and map markers are small STEX files read at
// boot. Several can appear on the very first draw of a new area.
const FIELD_SHEETS: &[u64] = &[
    0x5C3400E2F627C244,
    0x3E525519E1267A2F,
    0x5299CF12749CFEA8,
    0xEC5495AF5203239B,
    0x67A8790B81854771,
    0xCC525A20A93C34B1,
    0xD9CAF610DBB439A4,
];

const MIKADO_INTERIOR: u64 = 0xE8B1D523F2AB07A6;

pub fn anticipate(data: &Path, pack: &mut Pack, scale: u32) {
    let dir = data.join("cache");
    let path = dir.join("texture-order.bin");
    // Font sheets and shared artwork from boot, Load and the battle HUD in
    // the US game. Unknown or deselected IDs are ignored by the pack.
    const START: &[u64] = &[
        0xDADBE827280650E8,
        0x8B0A5F6AD1BCACA3,
        // Intro, title and load backgrounds appear immediately on scene entry.
        0x262C24587709006B,
        0x9CE5CF53AD6AE9D5,
        0xEE9EB449AD99B466,
        0xDD32DECE5573268E,
        0x329AB6F3C8A05953,
        0xDBEFBDDA6038E981,
        // Shared field prompts, dialogue backing and font page. These
        // sheets are read at boot, well before their first visible use.
        0xB8BD44587BF0924F,
        0xFA087B54112D604D,
        0x71B5988C6C5BB384,
        0xCC218EAA2D21D4D1,
        0x9792C340645884B9,
        0x5DA27C3D428252F7,
        0x06D574D07BDE51D6,
        0xA598428CB5C3BBDF,
        0xD1C946258B1C2E01,
        0xB0A329B3D604A0A5,
        0x0432363775C9B309,
        0x9555491904C50838,
        0xB1956F3C5A2D2331,
        0xD5924893AE93A3DB,
        0x8BD49B55CA596FC4,
        0x9E5E8A098B942D99,
        0x08DB91E36598486C,
        0x199C3A6ABD8863F1,
        0xF489D0A25E654C98,
        0x642C7B3D8C3C7A52,
        0x34E2D562E4FD5BF0,
        0x0E1DCFCB983DB893,
        0xCA9B0023ABA9A365,
        0x10DC5F33722BA654,
        0xEE85F83F53080744,
        0x4AB7C903D5A309DE,
        0xFFFA733D39DFA19F,
        0x266B19B92B31D2BF,
        0xF7EBF1386751514D,
        0x1065562703657F13,
    ];
    let order = fs::metadata(&path)
        .ok()
        .filter(|m| m.len() <= 4096)
        .and_then(|_| fs::read(&path).ok())
        .unwrap_or_default();
    let mut ids: Vec<_> = order
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| u64::from_le_bytes(*b))
        .collect();
    ids.extend(
        START
            .iter()
            .chain(FIELD_SHEETS)
            .filter(|id| !order.as_chunks::<8>().0.contains(&id.to_le_bytes())),
    );
    let kept = (1024 * scale).next_power_of_two().clamp(4096, 8192);
    pack.anticipate(&ids, kept, move |next| {
        use std::io::Write;
        let bytes: Vec<_> = next.iter().flat_map(|k| k.to_le_bytes()).collect();
        if bytes == order || fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir) {
            if file.write_all(&bytes).is_ok() {
                let _ = file.persist(&path);
            }
        }
    });
}

// Portraits depend on the save and the current lineup. Compute their
// replacement keys from the mounted RomFS, once per portrait and pack.
#[derive(Default)]
pub(crate) struct PartyPreview {
    pack: Weak<Pack>,
    hashes: BTreeMap<u16, Option<u64>>,
    requested: Option<(PreviewScene, [Option<u16>; 4])>,
    field_ticks: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PreviewScene {
    Arrival,
    Field,
    Mikado,
    Dialogue,
    Summon,
}

impl PreviewScene {
    fn sheets(self) -> &'static [u64] {
        match self {
            Self::Arrival => FIELD_SHEETS,
            Self::Summon => &[0x0432363775C9B309, 0x0E1DCFCB983DB893],
            // A district can lead straight into an interior without ever
            // showing the field. The guest opens its LZ11 file on draw.
            Self::Mikado => &[MIKADO_INTERIOR, 0x71B5988C6C5BB384, 0xFA087B54112D604D],
            // A conversation can read and draw its backdrop in one tick
            // and lead straight into combat. Keep the deployed portraits
            // and queue the battle strip behind the dialogue layers.
            Self::Dialogue => &[
                0x86469B5A21505330,
                0x71B5988C6C5BB384,
                0xFA087B54112D604D,
                0x10DC5F33722BA654,
                0xEE85F83F53080744,
                0xCA9B0023ABA9A365,
                0x4AB7C903D5A309DE,
                0xFFFA733D39DFA19F,
                0x0E1DCFCB983DB893,
                0x266B19B92B31D2BF,
                0x34E2D562E4FD5BF0,
            ],
            // Camp draws these sheets and the party together.
            Self::Field => &[
                0x10DC5F33722BA654,
                0xEE85F83F53080744,
                0x266B19B92B31D2BF,
                0x1065562703657F13,
                0x22E01C54B36E0CE3,
                0xC99373C75E13B2D5,
                0x445DB82A6F18B408,
                0x56B3A95E5F258F9C,
                0xD9CAF610DBB439A4,
            ],
        }
    }
}

impl PartyPreview {
    fn summon_preview(
        roster: &[Option<crate::battle::Unit>],
        row: usize,
        source: Option<u8>,
    ) -> [Option<u16>; 4] {
        let mut next = [None; 4];
        // Once a reserve is selected, the cursor moves to the deployed
        // party. Prepare the destination first, then the other targets.
        if let Some(source) = source {
            let first = if (1..4).contains(&row) { row } else { 1 };
            let slots = (first..4).chain(1..first).chain([usize::from(source)]);
            for (out, slot) in next.iter_mut().zip(slots) {
                *out = roster
                    .get(slot)
                    .and_then(Option::as_ref)
                    .map(|unit| unit.portrait)
                    .filter(|&id| id != u16::MAX);
            }
            return next;
        }
        // The stock includes deployed units. Skip those when predicting
        // the first eligible reserve before the guest positions its cursor.
        let mut index = 0;
        let start = if (4..roster.len()).contains(&row) {
            row
        } else {
            4
        };
        for unit in roster
            .iter()
            .skip(start)
            .chain(roster.iter().take(start).skip(4))
            .flatten()
        {
            if unit.portrait == u16::MAX
                || unit.lost()
                || unit.hp == 0
                || roster.iter().take(4).flatten().any(|u| u.id == unit.id)
                || next.contains(&Some(unit.portrait))
            {
                continue;
            }
            next[index] = Some(unit.portrait);
            index += 1;
            // Leave headroom for the UI and the next file read.
            if index == 2 {
                break;
            }
        }
        next
    }

    fn deployed(system: &zakuro_core::System) -> Option<[Option<u16>; 4]> {
        let mem = &system.memory;
        let root = mem
            .plain_read32(0x57f69c)
            .filter(|&v| (0x100000..0x40000000).contains(&v))?;
        let slots = crate::game::words::<4>(mem, root + 0x1d14 + 24)?;
        if !(1..=24).contains(&slots[3]) {
            return None;
        }
        let mut party = [Some(0), None, None, None];
        for (out, &slot) in party[1..].iter_mut().zip(&slots[..3]) {
            let Some(unit) = crate::battle::unit_address(mem, root, i16::from(slot)) else {
                continue;
            };
            let Some(id) = mem
                .plain_read32(unit + 0x60)
                .map(|v| (v >> 16) as u16)
                .filter(|&v| v != 0)
            else {
                continue;
            };
            *out = crate::battle::demon_model(mem, id).and_then(|model| model.checked_add(1));
        }
        Some(party)
    }

    pub fn update(&mut self, system: &zakuro_core::System, game: &crate::game::Game) {
        use crate::game::Page;
        let reserve = match game.view.page {
            Page::Units if game.view.mode == 4 => Some(game.view.row),
            Page::Camp => game
                .camp
                .as_ref()
                .filter(|c| {
                    c.group == 4
                        && c.entries
                            .get(usize::from(c.row))
                            .is_some_and(|e| e.id == 15)
                })
                .map(|_| 4),
            Page::List if game.view.mode == crate::inventory::MIKADO => None,
            Page::Field | Page::Dialogue => None,
            _ => return,
        };
        let Some(pack) = system.gpu.prewarming_pack() else {
            return;
        };
        let Some(title) = system.title.as_ref() else {
            return;
        };
        if !std::ptr::eq(self.pack.as_ptr(), Arc::as_ptr(pack)) {
            *self = Self {
                pack: Arc::downgrade(pack),
                ..Self::default()
            };
        }
        let (scene, party) = if game.view.page == Page::List {
            (PreviewScene::Mikado, [None; 4])
        } else if game.view.page == Page::Dialogue {
            let Some((PreviewScene::Arrival | PreviewScene::Field, party)) = self.requested else {
                return;
            };
            (PreviewScene::Dialogue, party)
        } else if let Some(row) = reserve {
            (
                PreviewScene::Summon,
                Self::summon_preview(&game.roster, usize::from(row), game.view.stock_source),
            )
        } else if let Some(deployed) = Self::deployed(system) {
            // The map markers arrive over the first few field refreshes.
            // Protect them before the much larger Camp sheets can evict
            // them, even when the worker finishes all four portraits early.
            let scene = if game.view.page == Page::Field && self.field_ticks < 16 {
                self.field_ticks += 1;
                PreviewScene::Arrival
            } else {
                PreviewScene::Field
            };
            (scene, deployed)
        } else {
            return;
        };
        if self.requested == Some((scene, party)) {
            return;
        }
        // Spread RomFS reads over successive refreshes. PNG decode and
        // upload staging use the same workers as the startup predictions.
        let mut ids = Vec::new();
        let mut read = false;
        let mut complete = true;
        for member in party.into_iter().flatten() {
            if !self.hashes.contains_key(&member) {
                if read {
                    complete = false;
                    continue;
                }
                read = true;
                let hash = crate::ui::assets::portrait_hash(title, member, pack);
                self.hashes.insert(member, hash);
            }
            ids.extend(self.hashes[&member]);
        }
        if complete {
            self.requested = Some((scene, party));
        }
        let portraits = ids.len();
        ids.extend_from_slice(scene.sheets());
        if matches!(scene, PreviewScene::Dialogue | PreviewScene::Mikado) {
            pack.prioritize_scene(&ids, portraits);
        } else {
            pack.prioritize(&ids);
        }
    }
}

#[test]
fn scene_hints_fit_beside_the_full_party() {
    for scene in [
        PreviewScene::Arrival,
        PreviewScene::Field,
        PreviewScene::Mikado,
        PreviewScene::Dialogue,
        PreviewScene::Summon,
    ] {
        let sheets = scene.sheets();
        // Pack::queue only considers its first sixteen candidates.
        assert!(4 + sheets.len() <= 16, "{scene:?}");
        for (i, id) in sheets.iter().enumerate() {
            assert!(!sheets[..i].contains(id), "{scene:?} {id:016X}");
        }
    }
}

#[test]
fn summon_preview_follows_stock_after_the_deployed_units() {
    let demon = |id, hp, ailments| {
        Some(crate::battle::Unit {
            id,
            portrait: id + 7,
            hp,
            ailments,
            ..Default::default()
        })
    };
    let roster = [
        demon(0, 10, 0),
        None,
        demon(1, 5, 0),
        None,
        demon(1, 5, 0),
        demon(2, 0, 0),
        demon(3, 5, 1 << 10),
        None,
        demon(4, 5, 0),
        demon(5, 5, 0),
        demon(6, 5, 0),
    ];
    assert_eq!(
        PartyPreview::summon_preview(&roster, 0, None),
        [Some(11), Some(12), None, None]
    );
    assert_eq!(
        PartyPreview::summon_preview(&roster, 10, None),
        [Some(13), Some(11), None, None]
    );
    assert_eq!(
        PartyPreview::summon_preview(&roster[..4], 0, None),
        [None; 4]
    );
    assert_eq!(
        PartyPreview::summon_preview(&roster, 2, Some(8)),
        [Some(8), None, None, Some(11)]
    );
    assert_eq!(
        PartyPreview::summon_preview(&roster, 3, Some(8)),
        [None, None, Some(8), Some(11)]
    );
}

#[derive(Default)]
pub struct Live {
    directory: Option<String>,
    pack: Weak<Pack>,
}
impl Live {
    pub fn mounted(&self) -> Option<Arc<Pack>> {
        self.pack.upgrade()
    }

    pub fn counts(&self, entry: &Entry) -> Option<(usize, usize)> {
        if self.directory.as_ref() != Some(&entry.directory) {
            return None;
        }
        self.pack.upgrade().map(|p| p.counts())
    }
    pub fn mount(&mut self, data: &Path, gpu: &mut zakuro_gpu::Gpu, entry: &Entry) {
        self.directory = Some(entry.directory.clone());
        let mut pack = entry.open(data);
        if let Some(pack) = pack.as_mut().filter(|_| entry.prewarm) {
            anticipate(data, pack, gpu.scale());
        }
        let pack = pack.map(Arc::new);
        if let Some(p) = pack.as_ref() {
            self.pack = Arc::downgrade(p)
        }
        let indexed = pack.as_ref().map_or(0, |p| p.counts().0);
        let mounted = gpu.set_texture_pack(pack);
        println!(
            "texture_pack={} selected={} indexed={indexed} mounted={mounted}",
            entry.name,
            entry.selected()
        );
    }
}
