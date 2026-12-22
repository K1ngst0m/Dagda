//! texture packs, pictures that replace a game's textures, laid out like Citra and Azahar read them
//! a pack is a folder of PNGs (in any folders under it),
//! each named tex1_<width>x<height>_<hash>_<format> for the texture it replaces,
//! the hash being CityHash64 of that texture,
//! plus a pack.json saying how the hash was taken and which way up the PNGs are
//! only textures read from memory get replaced, never one the GPU drew, and only on the host's GPU

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::format::morton_interleave;
use crate::texture::TextureFormat;

/// how a pack's hashes were taken
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hashing {
    /// of the texture's bytes as memory holds them, what pack.json's use_new_hash asks for
    Bytes,
    /// of the texture as Citra uploaded it, in rows from the bottom, the formats past RGBA4 decoded to RGBA8,
    /// what packs w/o a pack.json or w/ use_new_hash false were made w/
    Rows,
}

/// Applies to directory components, before traversal, hashing and duplicate resolution.
#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub exclude: Vec<String>,
    pub prewarm: bool,
}
impl Rules {
    pub fn validate(&self) -> Result<(), String> {
        if self.exclude.iter().any(|s| s.trim().is_empty() || matches!(s.as_str(), "." | "..") || s.contains(['/', '\\', '\0'])) {
            return Err("textures.exclude expects directory names, one component each".into());
        }
        Ok(())
    }
    fn excludes(&self, name: &str) -> bool {
        self.exclude.iter().any(|s| s.eq_ignore_ascii_case(name))
    }
}

/// a texture pack, its pictures by the hash of the texture each replaces
pub struct Pack {
    hashing: Hashing,
    materials: HashMap<u64, Arc<Material>>,
    history: Option<History>,
}

// Only texture IDs cross a session boundary. Reopening the current pack
// still applies the user's category selection and any updated PNG files.
struct History {
    plan: Arc<Mutex<Plan>>,
    seen: Mutex<(HashSet<u64>, Vec<u64>)>,
    save: Box<dyn Fn(&[u64]) + Send + Sync>,
}

impl Drop for History {
    fn drop(&mut self) {
        if let Ok((_, ordered)) = self.seen.get_mut() {
            if !ordered.is_empty() {
                (self.save)(ordered);
            }
        }
    }
}

/// one picture of a pack, read from disk once a texture it replaces gets drawn w/, and dropped once the GPU has it
pub struct Material {
    hash: u64,
    path: PathBuf,
    prewarm: bool,
    /// are the rows stored bottom up, so they get flipped on reading
    flipped: bool,
    state: Mutex<State>,
    decoded: AtomicBool,
}

enum State {
    OnDisk,
    /// being read, and if it's still wanted once it has been
    Reading { wanted: bool },
    Read(Arc<Picture>),
    Ahead { image: Arc<Picture>, kept: u32, _reservation: Reservation },
    /// unreadable, or bigger than the GPU takes, which was said once
    Broken,
}

/// a picture read, RGBA8 rows from the top, at its own size then at each half size down to a texel, one level after another
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<u8>,
    pub levels: Vec<Level>,
}

/// one size of a picture, where its bytes start in the texels
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub offset: usize,
    pub width: u32,
    pub height: u32,
}

/// the largest picture read, as big as any pack's
const MAX_SIZE: u32 = 8192;

impl Pack {
    /// Give a small, independent overlay priority over base artwork.
    /// Each material retains the orientation specified by its own pack.
    pub fn overlay(&mut self, other: Pack) {
        self.materials.extend(other.materials);
        self.hashing = other.hashing;
    }

    /// The pack in dir, none when it holds no picture.
    pub fn open(dir: &Path) -> Option<Pack> {
        Self::open_with(dir, &Rules::default())
    }

    pub fn open_with(dir: &Path, rules: &Rules) -> Option<Pack> {
        Self::open_filtered(dir, rules, |_| true)
    }

    /// Imports reject malformed mappings; loose legacy packs still allow fallback.
    pub fn validate_config(path: &Path) -> Result<(), String> {
        Config::parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map(drop)
    }

    /// Called once per recognized PNG, before duplicate hash resolution.
    /// Keep pack.json mappings and the normal directory traversal order.
    pub fn open_filtered(dir: &Path, rules: &Rules, mut include: impl FnMut(&Path) -> bool) -> Option<Pack> {
        if !dir.is_dir() {
            return None;
        }
        let mut files = Vec::new();
        let mut scanned = HashSet::from_iter(dir.canonicalize().ok());
        scan(dir, rules, 0, &mut scanned, &mut files);
        // the pack.json at the top, or for a pack put in w/ the folders around it (like its title id's) the one nearest the top
        let top = dir.join("pack.json");
        let nested = files.iter().filter(|path| path.file_name().is_some_and(|name| name == "pack.json")).min_by_key(|path| path.components().count());
        let config = match nested {
            Some(nested) if !top.is_file() => {
                log::info!("the texture pack's pack.json is {}", nested.display());
                Config::read(nested)
            }
            _ => Config::read(&top),
        };
        let mut materials: HashMap<u64, Arc<Material>> = HashMap::new();
        let (mut duplicates, mut other_formats) = (0, 0);
        for path in files {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
            let Some(hashes) = config.hashes(name, &mut other_formats) else { continue };
            if !include(path.strip_prefix(dir).ok()?) { continue; }
            for hash in hashes {
                // the first file in the order Windows lists them wins, like in Citra, and packs do hold the same picture twice
                match materials.entry(hash) {
                    std::collections::hash_map::Entry::Occupied(_) => duplicates += 1,
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(Arc::new(Material {
                            hash,
                            path: path.clone(),
                            prewarm: rules.prewarm,
                            decoded: AtomicBool::new(false),
                            flipped: !config.upright,
                            state: Mutex::new(State::OnDisk),
                        }));
                    }
                }
            }
        }
        if other_formats > 0 {
            log::warn!("{other_formats} pictures of the texture pack in {} are DDS or KTX, which Zakuro does not read, only PNG", dir.display());
        }
        if materials.is_empty() {
            return None;
        }
        let hashing = match config.hashing {
            Hashing::Bytes => "by their bytes",
            Hashing::Rows => "as Citra uploaded them",
        };
        log::info!(
            "texture pack in {}, {} pictures, textures hashed {hashing}{}",
            dir.display(),
            materials.len(),
            if duplicates > 0 { format!(", {duplicates} files left out for another of the same hash") } else { String::new() }
        );
        Some(Pack { hashing: config.hashing, materials, history: None })
    }

    /// Decode likely first uses on one worker during AOT startup. The
    /// foreground remains authoritative on a miss. Never queue the full pack.
    pub fn anticipate(&mut self, ids: &[u64], kept: u32, save: impl Fn(&[u64]) + Send + Sync + 'static) {
        if !self.materials.values().any(|m| m.prewarm) {
            return;
        }
        let jobs = ids.iter().take(512).filter_map(|k| self.materials.get(k)).map(Arc::downgrade).collect();
        let plan = Arc::new(Mutex::new(Plan { jobs, kept, ..Default::default() }));
        self.history = Some(History { plan: plan.clone(), seen: Mutex::default(), save: Box::new(save) });
        Plan::resume(&plan, 128 << 20);
    }

    pub(crate) fn prewarming(&self) -> bool {
        self.history.is_some()
    }

    /// Match source pixels for a speculative request. Only an actual draw
    /// belongs in the usage history or the decoded count.
    pub fn predict(&self, data: &[u8], format: TextureFormat, width: u32, height: u32) -> Option<u64> {
        self.lookup(data, format, width, height, &mut Vec::new(), &[]).map(|m| m.hash)
    }

    /// Promote a newly read file without displacing the active party hints.
    pub fn preview_file(&self, ids: &[u64]) {
        self.queue(ids, Hints::File);
    }

    /// Consecutive compressed sheets can be layers of one scene. The
    /// foreground may already be waiting to draw the first one while the
    /// decoder starts the next one. Give that first draw a bounded grace.
    pub fn preview_layer(&self, ids: &[u64]) {
        self.queue(ids, Hints::Layer);
    }

    /// Replace the party hints, keeping the same memory window as startup.
    pub fn prioritize(&self, ids: &[u64]) {
        self.queue(ids, Hints::Party(ids.len()));
    }

    /// Prefer the leading party entries over UI sheets. A scene layer
    /// can borrow portrait space until a read confirms the party is loading.
    pub fn prioritize_scene(&self, ids: &[u64], party: usize) {
        self.queue(ids, Hints::Party(party));
    }

    fn queue(&self, ids: &[u64], hints: Hints) {
        let Some(history) = &self.history else { return };
        let mut priority = Vec::new();
        let mut pinned = 0;
        for (i, id) in ids.iter().take(16).enumerate() {
            if let Some(m) = self.materials.get(id).filter(|m| !m.decoded.load(Ordering::Relaxed)) {
                let weak = Arc::downgrade(m);
                if !priority.iter().any(|other| weak.ptr_eq(other)) {
                    if matches!(hints, Hints::Party(n) if i < n) {
                        pinned += 1;
                    }
                    priority.push(weak);
                }
            }
        }
        let mut plan = history.plan.lock().unwrap_or_else(|e| e.into_inner());
        if let Hints::Party(_) = hints {
            plan.pinned = pinned;
            let previous = std::mem::replace(&mut plan.priority, priority.clone());
            plan.jobs.retain(|job| !previous.iter().any(|p| p.ptr_eq(job)));
        } else {
            let layered = matches!(hints, Hints::Layer);
            if priority.is_empty() {
                return;
            }
            // Battle loads the deployed portraits, then a burst of other
            // portraits that need not be drawn. Once the party is loading,
            // keep its accompanying UI until the next scene prediction.
            if layered && plan.priority[..plan.pinned].iter().any(|p| p.ptr_eq(&priority[0])) {
                plan.pinned = plan.priority.len();
            }
            if layered && plan.grace > 0 {
                plan.previous = std::mem::take(&mut plan.file);
            } else {
                plan.previous.clear();
            }
            plan.grace = if layered { 4 } else { 0 };
            plan.file.clone_from(&priority);
        }
        plan.jobs.retain(|job| !priority.iter().any(|p| p.ptr_eq(job)));
        for job in priority.into_iter().rev() {
            plan.jobs.push_front(job);
        }
        drop(plan);
        Plan::resume(&history.plan, 0);
    }

    #[cfg(any(feature = "vulkan", test))]
    pub(crate) fn advance_preview(&self) {
        let Some(history) = &self.history else { return };
        let Ok(mut plan) = history.plan.try_lock() else { return };
        if plan.grace > 0 {
            plan.grace -= 1;
            if plan.grace == 0 && !plan.previous.is_empty() {
                plan.previous.clear();
                drop(plan);
                Plan::resume(&history.plan, 0);
            }
        }
    }

    #[cfg(feature = "vulkan")]
    pub(crate) fn next_upload(&self) -> Option<Arc<Picture>> {
        // Never wait for a PNG or mark it as drawn. Weak references keep
        // the decoder's byte limit valid after consumption or a pack change.
        let mut plan = self.history.as_ref()?.plan.try_lock().ok()?;
        while let Some(item) = plan.ready.pop_front() {
            if let Some(pic) = item.upgrade() {
                return Some(pic);
            }
        }
        None
    }

    /// Distinct indexed keys and successful first decodes during this run.
    pub fn counts(&self) -> (usize, usize) {
        (self.materials.len(), self.materials.values().filter(|m| m.decoded.load(Ordering::Relaxed)).count())
    }

    /// the picture replacing a texture of these bytes, format and size,
    /// w/ rows where the texture is laid out for the hash when the pack hashes them like Citra did
    /// the hash pack.json doesn't ask for gets tried too, packs carry Citra's pack.json made for the other one, or pictures of both
    pub fn find(&self, data: &[u8], format: TextureFormat, width: u32, height: u32, rows: &mut Vec<u8>) -> Option<Arc<Material>> {
        self.find_decoded(data, format, width, height, rows, &[])
    }

    fn lookup(
        &self, data: &[u8], format: TextureFormat, width: u32, height: u32, rows: &mut Vec<u8>, texels: &[[u8; 4]],
    ) -> Option<&Arc<Material>> {
        let other = match self.hashing {
            Hashing::Bytes => Hashing::Rows,
            Hashing::Rows => Hashing::Bytes,
        };
        [self.hashing, other].into_iter().find_map(|hashing| {
            let id = if hashing == Hashing::Rows && reuse_rows(data, format, width, height, texels, rows) {
                cityhasher::hash(rows.as_slice())
            } else {
                hash(hashing, data, format, width, height, rows)?
            };
            self.materials.get(&id)
        })
    }

    pub(crate) fn find_decoded(
        &self, data: &[u8], format: TextureFormat, width: u32, height: u32, rows: &mut Vec<u8>, texels: &[[u8; 4]],
    ) -> Option<Arc<Material>> {
        let material = self.lookup(data, format, width, height, rows, texels)?;
        if let Some(history) = &self.history {
            let mut seen = history.seen.lock().unwrap_or_else(|e| e.into_inner());
            if seen.1.len() < 512 && seen.0.insert(material.hash) {
                seen.1.push(material.hash);
            }
        }
        Some(material.clone())
    }
}

enum Hints {
    File,
    Layer,
    Party(usize),
}

// Refill a bounded lookahead window as each image reaches VRAM. Never
// block a worker on capacity, nor keep an unmounted pack alive.
#[derive(Default)]
struct Plan {
    priority: Vec<std::sync::Weak<Material>>,
    pinned: usize,
    file: Vec<std::sync::Weak<Material>>,
    previous: Vec<std::sync::Weak<Material>>,
    grace: u8,
    ahead: Vec<(std::sync::Weak<Material>, usize)>,
    ready: std::collections::VecDeque<std::sync::Weak<Picture>>,
    jobs: std::collections::VecDeque<std::sync::Weak<Material>>,
    kept: u32,
    running: bool,
    remaining: usize,
}

struct Reservation(Arc<Mutex<Plan>>, usize, std::sync::Weak<Material>);

impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).ahead.retain(|(m, _)| !m.ptr_eq(&self.2));
        Plan::resume(&self.0, self.1);
    }
}

impl Plan {
    fn resume(plan: &Arc<Mutex<Self>>, returned: usize) {
        let mut queue = plan.lock().unwrap_or_else(|e| e.into_inner());
        queue.remaining += returned;
        if !queue.running && !queue.jobs.is_empty() {
            queue.running = true;
            let task = plan.clone();
            readers().spawn(move || Self::run(task));
        }
    }

    // Only the worker evicts speculative images. Release the queue lock
    // before touching a material: dropping its reservation wakes the queue.
    fn reserve(plan: &Arc<Mutex<Self>>, job: &std::sync::Weak<Material>, bytes: usize) -> bool {
        loop {
            let mut q = plan.lock().unwrap_or_else(|e| e.into_inner());
            if bytes <= q.remaining {
                q.remaining -= bytes;
                return true;
            }
            // A file read is stronger evidence than guessed menu art.
            // Only the file job may borrow that space. Keep both active
            // layers and the actual party, even while a job is blocked.
            let incoming = q.file.iter().any(|p| p.ptr_eq(job));
            let keep = if incoming { q.pinned } else { q.priority.len() };
            let active = |m| q.file.iter().chain(&q.previous).any(|p| p.ptr_eq(m));
            let protected = |m| active(m) || q.priority[..keep].iter().any(|p| p.ptr_eq(m));
            // An oversized party portrait can remain blocked by the
            // active roster. Do not clear the whole window on a request
            // that still would not fit after evicting every unused hint.
            let evict = protected(job).then(|| {
                let available = q.ahead.iter().filter(|(m, _)| !protected(m)).map(|(_, n)| n).sum::<usize>();
                if bytes > q.remaining + available {
                    // A warm startup can fit a single large portrait that
                    // was blocked on the cold run. Allow a real dialogue
                    // layer to borrow it only if that makes the job fit.
                    // A confirmed battle keeps its entire prediction.
                    if incoming && q.grace > 0 && q.pinned < q.priority.len() {
                        return q.ahead.iter().enumerate()
                            .filter(|(_, (m, size))| !active(m) && protected(m) && bytes <= q.remaining + available + size)
                            .max_by_key(|(_, (_, size))| *size)
                            .map(|(i, _)| i);
                    }
                    return None;
                }
                q.ahead.iter().rposition(|(m, _)| !protected(m) && !q.priority[keep..].iter().any(|p| p.ptr_eq(m)))
                    .or_else(|| q.ahead.iter().rposition(|(m, _)| !protected(m)))
            }).flatten();
            let Some(index) = evict else {
                q.jobs.push_front(job.clone());
                q.running = false;
                return false;
            };
            let (old, _) = q.ahead.remove(index);
            drop(q);
            if let Some(m) = old.upgrade() {
                let mut state = m.state.lock().unwrap_or_else(|e| e.into_inner());
                if matches!(*state, State::Ahead { .. }) && !m.decoded.load(Ordering::Relaxed) {
                    *state = State::OnDisk;
                    plan.lock().unwrap_or_else(|e| e.into_inner()).jobs.push_back(old);
                }
            }
        }
    }

    fn run(plan: Arc<Mutex<Self>>) {
        loop {
            let (job, kept) = {
                let mut q = plan.lock().unwrap_or_else(|e| e.into_inner());
                let Some(job) = q.jobs.pop_front() else {
                    q.running = false;
                    return;
                };
                (job, q.kept)
            };
            let Some(material) = job.upgrade() else { continue };
            if material.decoded.load(Ordering::Relaxed) {
                continue;
            }
            let Some(bytes) = material.estimate(kept) else { continue };
            if material.state.lock().is_ok_and(|s| matches!(*s, State::Ahead { .. })) {
                continue;
            }
            if !Self::reserve(&plan, &job, bytes) {
                return;
            }
            let ticket = Reservation(plan.clone(), bytes, job.clone());
            // Lock one material only. A racing draw either wins and loads
            // synchronously, or waits for this PNG without any fallback pop.
            let mut state = material.state.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(*state, State::OnDisk) && !material.decoded.load(Ordering::Relaxed) {
                if let Ok(image) = read_png(&material.path, material.flipped, kept) {
                    if image.texels.capacity() <= bytes {
                        let image = Arc::new(image);
                        let mut q = plan.lock().unwrap_or_else(|e| e.into_inner());
                        q.ahead.push((job, bytes));
                        q.ready.push_back(Arc::downgrade(&image));
                        *state = State::Ahead { image, kept, _reservation: ticket };
                    }
                }
            }
        }
    }
}

impl Material {
    // Count the base level and all mips before allocating. Oversize jobs
    // that cannot fit the window go through the normal first-use path.
    fn estimate(&self, kept: u32) -> Option<usize> {
        use std::io::Read;
        let mut header = [0; 24];
        std::fs::File::open(&self.path).ok()?.read_exact(&mut header).ok()?;
        let mut w = u32::from_be_bytes(header[16..20].try_into().ok()?);
        let mut h = u32::from_be_bytes(header[20..24].try_into().ok()?);
        if w == 0 || h == 0 || w > MAX_SIZE || h > MAX_SIZE || kept == 0 {
            return None;
        }
        while w > kept || h > kept {
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        let bytes = (w * h * 4) as usize + mip_bytes(w, h);
        (bytes <= 128 << 20).then_some(bytes)
    }

    pub(crate) fn prewarm(&self) -> bool {
        self.prewarm
    }

    /// the hash of the textures it replaces, which tells its pictures apart
    pub fn hash(&self) -> u64 {
        self.hash
    }

    /// the picture once it's been read, otherwise none, starting to read it unless that's under way or failed b4
    /// one wider or taller than kept gets halved down to it, the GPU draws no finer
    pub fn picture(self: &Arc<Self>, kept: u32) -> Option<Arc<Picture>> {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(&*state, State::Ahead { kept: size, .. } if *size != kept) {
            *state = State::OnDisk;
        }
        match &mut *state {
            State::Read(picture) => Some(picture.clone()),
            State::Ahead { image, .. } => {
                if !self.decoded.swap(true, Ordering::Relaxed) {
                    log::debug!("preloaded replacement {:016X} before first draw", self.hash);
                }
                Some(image.clone())
            }
            // Opt-in profiles prepare a cold picture before the first draw
            // can sample it. Never eagerly expand a whole multi-GB pack.
            State::OnDisk if self.prewarm => {
                *state = State::Reading { wanted: true };
                drop(state);
                self.read(kept);
                let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if let State::Read(picture) = &*state {
                    log::debug!("prepared replacement {:016X} before first draw", self.hash);
                    Some(picture.clone())
                } else {
                    None
                }
            }
            State::OnDisk => {
                *state = State::Reading { wanted: true };
                let material = Arc::downgrade(self);
                readers().spawn(move || {
                    // a game closed meanwhile takes its pack with it
                    if let Some(material) = material.upgrade() {
                        material.read(kept);
                    }
                });
                None
            }
            State::Reading { wanted } => {
                *wanted = true;
                None
            }
            State::Broken => None,
        }
    }

    fn read(&self, kept: u32) {
        let read = read_png(&self.path, self.flipped, kept);
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *state = match (&*state, read) {
            (State::Broken, _) => return,
            (_, Err(error)) => {
                log::warn!("could not read the texture pack's {}, {error}", self.path.display());
                State::Broken
            }
            (State::Reading { wanted: true }, Ok(picture)) => {
                self.decoded.store(true, Ordering::Relaxed);
                State::Read(Arc::new(picture))
            }
            // let go of while it was read
            _ => State::OnDisk,
        };
    }

    /// the GPU has the picture, or no longer draws what it replaces,
    /// so the memory it took goes (also once a read under way ends), and it gets read again when needed again
    pub fn release(&self) {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match &mut *state {
            State::Read(_) | State::Ahead { .. } => *state = State::OnDisk,
            State::Reading { wanted } => *wanted = false,
            State::OnDisk | State::Broken => {}
        }
    }

    /// the GPU can't take the picture, the texture stays as is
    pub fn refuse(&self) {
        *self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = State::Broken;
    }
}

/// the threads pictures get read on, half the cores and at most four, so the game goes on meanwhile
fn readers() -> &'static rayon::ThreadPool {
    static READERS: OnceLock<rayon::ThreadPool> = OnceLock::new();
    READERS.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, |cores| cores.get());
        rayon::ThreadPoolBuilder::new()
            .num_threads((cores / 2).clamp(1, 2))
            .thread_name(|index| format!("texture pack {index}"))
            .build()
            .expect("threads to read texture packs on")
    })
}

/// what pack.json says, or what holds without one
#[derive(Debug, PartialEq)]
struct Config {
    hashing: Hashing,
    /// are the PNGs stored w/ their top row first, as dumped, pack.json's flip_png_files
    upright: bool,
    /// file names pack.json gives hashes to, besides the hash in a name
    mapped: HashMap<String, Vec<u64>>,
}

impl Config {
    fn read(path: &Path) -> Config {
        // w/o a pack.json the hashes are Citra's from b4 pack.json
        let legacy = Config { hashing: Hashing::Rows, upright: true, mapped: HashMap::new() };
        let text = match std::fs::read(path) {
            Ok(bytes) if !bytes.is_empty() => String::from_utf8_lossy(&bytes).into_owned(),
            _ => return legacy,
        };
        match Config::parse(&text) {
            Ok(config) => config,
            Err(error) => {
                log::warn!("could not read {}, {error}, taking the pack as one without it", path.display());
                legacy
            }
        }
    }

    /// the options missing from a pack.json are the ones Citra starts w/, where it would stop
    fn parse(text: &str) -> Result<Config, String> {
        let json: serde_json::Value = serde_json::from_str(&without_comments(text.trim_start_matches('\u{feff}'))).map_err(|error| error.to_string())?;
        let option = |name: &str, default: bool| json["options"][name].as_bool().unwrap_or(default);
        let hashing = if option("use_new_hash", true) { Hashing::Bytes } else { Hashing::Rows };
        let mut mapped: HashMap<String, Vec<u64>> = HashMap::new();
        if let Some(textures) = json["textures"].as_object() {
            for (key, value) in textures {
                let Some(hash) = leading_hex(key.trim_start()) else {
                    log::warn!("the texture pack's pack.json maps {key}, which is not a hash");
                    continue;
                };
                let files = match value {
                    serde_json::Value::String(file) => vec![file.as_str()],
                    serde_json::Value::Array(files) => files.iter().filter_map(serde_json::Value::as_str).collect(),
                    _ => Vec::new(),
                };
                for file in files {
                    // a path in it stands for the file of that name anywhere
                    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
                    mapped.entry(name.to_owned()).or_default().push(hash);
                }
            }
        }
        Ok(Config { hashing, upright: option("flip_png_files", true), mapped })
    }

    /// the hashes a file of the pack replaces textures of, none when it isn't a color picture Zakuro reads, counting DDS and KTX ones
    fn hashes(&self, name: &str, other_formats: &mut usize) -> Option<Vec<u64>> {
        // a name, then the kind of map it is, then the format, like Citra splits them, the format in lowercase
        let parts: Vec<&str> = name.split('.').collect();
        if parts.len() < 2 || parts.len() > 3 {
            return None;
        }
        // in any case, since Citra b4 Azahar took .PNG, which packs have
        match parts[parts.len() - 1].to_ascii_lowercase().as_str() {
            "png" => {}
            "dds" | "ktx" => {
                *other_formats += 1;
                return None;
            }
            _ => return None,
        }
        // normal maps, only Citra's OpenGL renderer draws w/ those
        if parts.len() == 3 && parts[1].eq_ignore_ascii_case("norm") {
            return None;
        }
        let mut hashes = self.mapped.get(name).cloned().unwrap_or_default();
        if let Some(hash) = name_hash(parts[0]) {
            if !hashes.contains(&hash) {
                hashes.push(hash);
            }
        }
        (!hashes.is_empty()).then_some(hashes)
    }
}

/// the hash in a picture's name, tex1_<width>x<height>_<hash>_<format> w/ anything after, like Azahar's _mip0
fn name_hash(name: &str) -> Option<u64> {
    // what follows a decimal number text starts with
    fn decimal(text: &str) -> Option<&str> {
        let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        (end > 0).then(|| &text[end..])
    }
    let rest = name.strip_prefix("tex1_")?;
    let rest = decimal(rest)?.strip_prefix('x')?;
    let rest = decimal(rest)?.strip_prefix('_')?;
    let rest = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).unwrap_or(rest);
    let end = rest.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(rest.len());
    let hash = u64::from_str_radix(&rest[..end], 16).ok()?;
    decimal(rest[end..].strip_prefix('_')?)?;
    Some(hash)
}

/// the hexadecimal number text starts with
fn leading_hex(text: &str) -> Option<u64> {
    let text = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    let end = text.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(text.len());
    u64::from_str_radix(&text[..end], 16).ok()
}

/// JSON w/ its // and /* */ comments taken out, which Citra allows
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut string = false;
    while let Some(c) = chars.next() {
        if string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                while chars.next_if(|&c| c != '\n').is_some() {}
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    out
}

/// every file under dir, each folder's entries in the order Windows lists them,
/// which decides between pictures of the same hash like in Citra
/// links get followed, to a folder not scanned already
fn scan(dir: &Path, rules: &Rules, depth: u32, scanned: &mut HashSet<PathBuf>, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<(String, PathBuf)> =
        entries.filter_map(Result::ok).map(|entry| (entry.file_name().to_string_lossy().to_uppercase(), entry.path())).collect();
    entries.sort();
    for (name, path) in entries {
        if path.is_dir() {
            if rules.excludes(&name) {
                continue;
            }
            let new = path.canonicalize().is_ok_and(|real| scanned.insert(real));
            if new && depth < 64 {
                scan(&path, rules, depth + 1, scanned, files);
            }
        } else {
            files.push(path);
        }
    }
}

/// Identity of a texture's raw base level, independent of pack layout.
pub fn texture_id(bytes: &[u8]) -> u64 {
    cityhasher::hash(bytes)
}

/// a texture's hash as the pack's were taken, none for a texture no pack can have
pub fn hash(hashing: Hashing, data: &[u8], format: TextureFormat, width: u32, height: u32, rows: &mut Vec<u8>) -> Option<u64> {
    if matches!(format, TextureFormat::Unknown(_)) {
        return None;
    }
    match hashing {
        Hashing::Bytes => Some(cityhasher::hash(data)),
        Hashing::Rows => {
            citra_rows(data, format, width, height, rows)?;
            Some(cityhasher::hash(rows.as_slice()))
        }
    }
}

/// bytes a texel takes laid out as Citra uploaded it
fn row_bytes(format: TextureFormat) -> usize {
    match format {
        TextureFormat::Rgb8 => 3,
        TextureFormat::Rgba5551 | TextureFormat::Rgb565 | TextureFormat::Rgba4 => 2,
        _ => 4,
    }
}

/// e4 of Citra's color conversions, a 4 bit value made 8 bits
fn expand4(value: u8) -> u8 {
    (value & 15) * 17
}

/// Citra hashes rows from the bottom. Reuse decoded RGBA where both
/// decoders agree, including the alpha plane. Citra wraps out-of-range
/// differential colours, so those textures still use its own decoder.
fn reuse_rows(data: &[u8], format: TextureFormat, w: u32, h: u32, texels: &[[u8; 4]], rows: &mut Vec<u8>) -> bool {
    if w == 0 || h == 0 || (w | h) & 7 != 0 || texels.len() != w as usize * h as usize {
        return false;
    }
    match format {
        TextureFormat::Etc1 | TextureFormat::Etc1A4 => {
            let n = if format == TextureFormat::Etc1 { 8 } else { 16 };
            if data.chunks_exact(n).any(|block| {
                let end = &block[n-4..];
                end[0] & 2 != 0 && end[1..].iter().any(|&c| {
                    let delta = ((c << 5) as i8 >> 5) as u8;
                    (c >> 3).wrapping_add(delta) > 31
                })
            }) {
                return false;
            }
        }
        TextureFormat::La8 | TextureFormat::La4 | TextureFormat::L8 | TextureFormat::L4
        | TextureFormat::A8 | TextureFormat::A4 => {}
        _ => return false,
    }
    rows.clear();
    rows.reserve(texels.len() * 4);
    for row in texels.rchunks_exact(w as usize) {
        rows.extend_from_slice(row.as_flattened());
    }
    true
}

/// lays a texture out as Citra uploaded it, in rows from the bottom,
/// the first five formats in their own bytes and the rest decoded to RGBA8 like Citra decoded them
/// that differs from texture.rs for HILO8 and for ETC1 colors past the ends of their range, so it's a decoder of its own
fn citra_rows(data: &[u8], format: TextureFormat, width: u32, height: u32, out: &mut Vec<u8>) -> Option<()> {
    let (width, height) = (width as usize, height as usize);
    let size = width * height * format.bits_per_pixel() as usize / 8;
    if width % 8 != 0 || height % 8 != 0 || data.len() < size {
        return None;
    }
    let data = &data[..size];
    // Each supported format below writes every output byte. Keep the
    // scratch capacity and avoid zeroing rows before rewriting them.
    out.resize(width * height * row_bytes(format), 0);
    let (rows, sizes) = (out.as_mut_slice(), (width, height));
    match format {
        TextureFormat::Rgba8 => untile::<4, 4>(data, rows, sizes, |texel| texel),
        TextureFormat::Rgb8 => untile::<3, 3>(data, rows, sizes, |texel| texel),
        TextureFormat::Rgba5551 | TextureFormat::Rgb565 | TextureFormat::Rgba4 => untile::<2, 2>(data, rows, sizes, |texel| texel),
        TextureFormat::La8 => untile::<2, 4>(data, rows, sizes, |[a, i]| [i, i, i, a]),
        TextureFormat::Hilo8 => untile::<2, 4>(data, rows, sizes, |[low, high]| [high, low, 0, 255]),
        TextureFormat::L8 => untile::<1, 4>(data, rows, sizes, |[i]| [i, i, i, 255]),
        TextureFormat::A8 => untile::<1, 4>(data, rows, sizes, |[a]| [0, 0, 0, a]),
        TextureFormat::La4 => untile::<1, 4>(data, rows, sizes, |[texel]| {
            let (i, a) = (expand4(texel >> 4), expand4(texel));
            [i, i, i, a]
        }),
        TextureFormat::L4 => untile_nibbles(data, rows, sizes, |n| [expand4(n), expand4(n), expand4(n), 255]),
        TextureFormat::A4 => untile_nibbles(data, rows, sizes, |n| [0, 0, 0, expand4(n)]),
        TextureFormat::Etc1 => untile_etc1::<true>(data, rows, sizes, false),
        TextureFormat::Etc1A4 => untile_etc1::<true>(data, rows, sizes, true),
        TextureFormat::Unknown(_) => return None,
    }
    Some(())
}

/// where each texel of an 8x8 tile lies, by its place in memory
const PLACES: [(usize, usize); 64] = {
    let mut places = [(0, 0); 64];
    let mut y = 0;
    while y < 8 {
        let mut x = 0;
        while x < 8 {
            places[morton_interleave(x, y) as usize] = (x as usize, y as usize);
            x += 1;
        }
        y += 1;
    }
    places
};

/// where a tile of a texture starts in rows from the bottom, its first row of memory the last of its rows there,
/// and the texels across a row
fn tile_start(index: usize, (width, height): (usize, usize)) -> usize {
    let tiles_across = width / 8;
    let (left, top) = (index % tiles_across * 8, index / tiles_across * 8);
    (height - 1 - top) * width + left
}

/// lays out texels that take IN bytes in memory as OUT bytes each
fn untile<const IN: usize, const OUT: usize>(data: &[u8], rows: &mut [u8], sizes: (usize, usize), convert: impl Fn([u8; IN]) -> [u8; OUT]) {
    let rows = rows.as_chunks_mut::<OUT>().0;
    let (w, h) = sizes;
    for (index, tile) in data.as_chunks::<IN>().0.as_chunks::<64>().0.iter().enumerate() {
        let left = (index % (w / 8)) * 8;
        let bottom = h - 2 - index / (w / 8) * 8;
        // Source 2x2 groups are consecutive. Emit two reversed rows at
        // once, preserving packed bytes for the five colour formats.
        for (pair, start) in [0, 8, 32, 40].into_iter().enumerate() {
            let at = (bottom - pair * 2) * w + left;
            let (above, below) = rows[at..].split_at_mut(w);
            let (a, b) = (&mut below[..8], &mut above[..8]);
            for (x, dx) in [0, 1, 4, 5, 16, 17, 20, 21].into_iter().enumerate() {
                a[x] = convert(tile[start + dx]);
                b[x] = convert(tile[start + dx + 2]);
            }
        }
    }
}

/// same for 4 bit texels, two to a byte, the first in the low bits
fn untile_nibbles(data: &[u8], rows: &mut [u8], sizes: (usize, usize), convert: impl Fn(u8) -> [u8; 4]) {
    let rows = rows.as_chunks_mut::<4>().0;
    for (index, tile) in data.as_chunks::<32>().0.iter().enumerate() {
        let start = tile_start(index, sizes);
        for (&byte, places) in tile.iter().zip(PLACES.as_chunks::<2>().0) {
            let [(x0, y0), (x1, y1)] = *places;
            rows[start - y0 * sizes.0 + x0] = convert(byte & 15);
            rows[start - y1 * sizes.0 + x1] = convert(byte >> 4);
        }
    }
}

/// same for ETC1 blocks, four 4x4 ones to a tile, across then down, each after 8 bytes of 4 bit alphas in ETC1A4
// Host textures are top down with clamped differential components.
// Pack hashes use Citra's bottom-up rows and wrapping differential colours.
pub(crate) fn untile_etc1<const CITRA: bool>(data: &[u8], rows: &mut [u8], sizes: (usize, usize), alpha: bool) {
    #[cfg(target_arch = "x86_64")]
    if sizes.0 > 0 && (sizes.0 | sizes.1) & 7 == 0 && std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 was detected and every tile has eight full rows.
        return unsafe { etc_avx::untile::<CITRA>(data, rows, sizes, alpha) };
    }
    untile_etc1_scalar::<CITRA>(data, rows, sizes, alpha);
}

fn untile_etc1_scalar<const CITRA: bool>(data: &[u8], rows: &mut [u8], sizes: (usize, usize), alpha: bool) {
    let rows = rows.as_chunks_mut::<4>().0;
    let block_bytes = if alpha { 16 } else { 8 };
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().expect("8 bytes"));
    for (index, block) in data.chunks_exact(block_bytes).enumerate() {
        let (tile, inside) = (index / 4, index % 4);
        let columns = sizes.0 / 8;
        let top = tile / columns * 8 + inside / 2 * 4;
        let left = tile % columns * 8 + inside % 2 * 4;
        let (alphas, color) = if alpha { (word(&block[..8]), word(&block[8..])) } else { (u64::MAX, word(block)) };
        let colors = etc1_colors::<CITRA>(color);
        let flip = color >> 32 & 1 != 0;
        for x in 0..4 {
            for y in 0..4 {
                // a texel's two bits are 16 apart, numbered down the columns
                let texel = 4 * x + y;
                let second = usize::from(if flip { y >= 2 } else { x >= 2 });
                let pick = ((color >> (16 + texel) & 1) << 1 | color >> texel & 1) as usize;
                let [r, g, b] = colors[second][pick];
                let base = if CITRA { sizes.1 - 1 - top - y } else { top + y } * sizes.0 + left;
                rows[base + x] = [r, g, b, expand4((alphas >> (4 * texel)) as u8)];
            }
        }
    }
}

/// how far ETC1's tables move a texel from its half's color
const ETC1_MODIFIERS: [[i32; 2]; 8] = [[2, 8], [5, 17], [9, 29], [13, 42], [18, 60], [24, 80], [33, 106], [47, 183]];

#[cfg(target_arch = "x86_64")]
mod etc_avx;

#[inline]
fn etc1_base<const CITRA: bool>(block: u64, second: bool) -> [u8;3] {
    if block >> 33 & 1 != 0 {
        [59, 51, 43].map(|shift| {
            let value = (block >> shift & 31) as i32;
            let delta = ((block >> (shift - 3) & 7) as i32) << 29 >> 29;
            let value = if second { value + delta } else { value };
            let value = if CITRA { value as u8 as u32 } else { value.clamp(0, 31) as u32 };
            (value << 3 | value >> 2) as u8
        })
    } else {
        // each half's 4 bit colors, the second half's 4 bits below the first's
        let below = if second { 4 } else { 0 };
        [60, 52, 44].map(|shift| expand4((block >> (shift - below)) as u8))
    }
}

/// the colors the texels of an ETC1 block read as a little endian word can take, for each of its halves,
/// by a texel's two bits, the high one moving the color down
/// a differential color past 5 bits wraps, like Citra has it
fn etc1_colors<const CITRA: bool>(block: u64) -> [[[u8; 3]; 4]; 2] {
    [false, true].map(|second| {
        let base = etc1_base::<CITRA>(block, second);
        let table_shift = if second { 34 } else { 37 };
        let [small, large] = ETC1_MODIFIERS[(block >> table_shift & 7) as usize];
        [small, large, -small, -large].map(|modifier| base.map(|c| (c as i32 + modifier).clamp(0, 255) as u8))
    })
}

/// a PNG as RGBA8 rows from the top, flipped when stored from the bottom, halved down to kept, w/ its smaller sizes after it
fn read_png(path: &Path, flipped: bool, kept: u32) -> Result<Picture, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut decoder = png::Decoder::new_with_limits(std::io::BufReader::new(file), png::Limits { bytes: 1 << 30 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    // the size first, b4 memory for the picture gets taken
    let (width, height) = (reader.info().width, reader.info().height);
    if width == 0 || height == 0 || width > MAX_SIZE || height > MAX_SIZE {
        return Err(format!("it is {width}x{height}"));
    }
    let size = reader.output_buffer_size().ok_or("it is too big")?;
    // Allocate the mip chain with the base surface. Growing a large
    // allocation after the PNG has filled it can copy the entire image.
    let mut buffer = Vec::with_capacity(if width <= kept && height <= kept && size == (width * height * 4) as usize {
        size + mip_bytes(width, height)
    } else {
        size
    });
    buffer.resize(size, 0);
    let info = reader.next_frame(&mut buffer).map_err(|error| error.to_string())?;
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("its palette was not expanded".to_owned()),
    };
    let (w, h) = (width as usize, height as usize);
    let mut texels = if channels == 4 && info.line_size == w * 4 {
        buffer.truncate(w * h * 4);
        if flipped {
            let (top, bottom) = buffer.split_at_mut(h / 2 * w * 4);
            for (first, last) in top.chunks_exact_mut(w * 4).zip(bottom.rchunks_exact_mut(w * 4)) {
                first.swap_with_slice(last);
            }
        }
        buffer
    } else {
        let mut texels = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            let source = if flipped { h - 1 - row } else { row };
            let line = &buffer[source * info.line_size..][..w * channels];
            match channels {
                4 => texels.extend_from_slice(line),
                3 => line.as_chunks::<3>().0.iter().for_each(|&[r, g, b]| texels.extend_from_slice(&[r, g, b, 255])),
                2 => line.as_chunks::<2>().0.iter().for_each(|&[i, a]| texels.extend_from_slice(&[i, i, i, a])),
                _ => line.iter().for_each(|&p| texels.extend_from_slice(&[p, p, p, 255])),
            }
        }
        texels
    };
    let mut top = Level { offset: 0, width, height };
    while top.width > kept || top.height > kept {
        let smaller = halve(&mut texels, top);
        texels = texels.split_off(smaller.offset);
        top = Level { offset: 0, ..smaller };
    }
    // Exact reservation keeps a 4096x2048 picture below 43 MiB.
    // Narrow font sheets can have more than one third of a level of mips.
    texels.reserve_exact(mip_bytes(top.width, top.height));
    let mut levels = vec![top];
    while let Some(&above) = levels.last().filter(|level| level.width > 1 || level.height > 1) {
        levels.push(halve(&mut texels, above));
    }
    Ok(Picture { width: top.width, height: top.height, texels, levels })
}

fn mip_bytes(mut w: u32, mut h: u32) -> usize {
    let mut extra = 0;
    while w > 1 || h > 1 {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        extra += (w * h * 4) as usize;
    }
    extra
}

/// adds the level half the size of above to texels, each of its texels the average of 2x2 of above's,
/// colors weighed by their alpha, so the color of clear texels (black in most pictures) doesn't darken the edges
/// of what shows
fn halve(texels: &mut Vec<u8>, above: Level) -> Level {
    let level = Level { offset: texels.len(), width: (above.width / 2).max(1), height: (above.height / 2).max(1) };
    let (above_width, above_height) = (above.width as usize, above.height as usize);
    for y in 0..level.height as usize {
        // a level one texel high or wide takes the same texel twice
        let rows = [(2 * y).min(above_height - 1), (2 * y + 1).min(above_height - 1)];
        // Constant alpha reduces the weighted mean to the arithmetic
        // mean, including a fully transparent block. Treat channels as
        // separate 16-bit lanes so the four sums never carry into a neighbour.
        let pair = |row: usize| above.offset + row * above_width * 4;
        for x in 0..level.width as usize {
            if above_width > 1 {
                let pixels = |row| {
                    let at = pair(row) + 8 * x;
                    u64::from_le_bytes(texels[at..at + 8].try_into().unwrap())
                };
                let (a, b) = (pixels(rows[0]), pixels(rows[1]));
                if (a ^ b | a ^ a.rotate_left(32)) & 0xff00_0000_ff00_0000 == 0 {
                    let average = |p: u64, q: u64| {
                        let mask = 0x00ff_00ff_00ff_00ff;
                        let total = (p & mask) + (q & mask);
                        (((total & 0xffff_ffff) + (total >> 32) + 0x0002_0002) >> 2) as u32 & 0x00ff_00ff
                    };
                    let rgba = average(a, b) | (average(a >> 8, b >> 8) << 8);
                    texels.extend_from_slice(&rgba.to_le_bytes());
                    continue;
                }
            }
            let columns = [(2 * x).min(above_width - 1), (2 * x + 1).min(above_width - 1)];
            let (mut weighed, mut plain, mut alpha) = ([0u32; 3], [0u32; 3], 0u32);
            for row in rows {
                for column in columns {
                    let at = above.offset + (row * above_width + column) * 4;
                    let a = texels[at + 3] as u32;
                    for channel in 0..3 {
                        weighed[channel] += texels[at + channel] as u32 * a;
                        plain[channel] += texels[at + channel] as u32;
                    }
                    alpha += a;
                }
            }
            let [r, g, b] = match alpha {
                0 => plain.map(|total| ((total + 2) / 4) as u8),
                _ => weighed.map(|total| ((total + alpha / 2) / alpha) as u8),
            };
            texels.extend_from_slice(&[r, g, b, ((alpha + 2) / 4) as u8]);
        }
    }
    level
}

/// ZAKURO_TEXTURE_HASHES=<file> writes each texture's hashes there when first seen, its size and format,
/// then by its bytes and as Citra uploaded it, to check them against a pack's names
/// ZAKURO_DUMP_TEXTURES=<folder> saves each one there like Citra names a picture w/o a pack.json,
/// at ZAKURO_DUMP_SCALE times its size, as a start for a pack
pub(crate) fn record(data: &[u8], texels: &[[u8; 4]], format: TextureFormat, width: u32, height: u32) {
    /// the file, the folder, the scale, and the textures already seen
    type Record = Mutex<(Option<std::fs::File>, Option<PathBuf>, u32, std::collections::HashSet<u64>)>;
    static RECORD: OnceLock<Record> = OnceLock::new();
    let record = RECORD.get_or_init(|| {
        let file = std::env::var_os("ZAKURO_TEXTURE_HASHES").and_then(|path| std::fs::OpenOptions::new().create(true).append(true).open(path).ok());
        let dump = std::env::var_os("ZAKURO_DUMP_TEXTURES").map(PathBuf::from);
        let scale = std::env::var("ZAKURO_DUMP_SCALE").ok().and_then(|scale| scale.parse().ok()).unwrap_or(1u32).clamp(1, 8);
        Mutex::new((file, dump, scale, std::collections::HashSet::new()))
    });
    let mut rows = Vec::new();
    let (Some(bytes), Some(laid_out)) = (
        hash(Hashing::Bytes, data, format, width, height, &mut rows),
        hash(Hashing::Rows, data, format, width, height, &mut rows),
    ) else {
        return;
    };
    let mut record = record.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (file, dump, scale, seen) = &mut *record;
    if !seen.insert(bytes) {
        return;
    }
    let number = match format {
        TextureFormat::Unknown(number) => number,
        _ => (0..14).find(|&number| TextureFormat::from_raw(number) == format).unwrap_or(0),
    };
    if let Some(file) = file {
        let _ = std::io::Write::write_all(file, format!("{width}x{height} {number} {bytes:016X} {laid_out:016X}\n").as_bytes());
    }
    if let Some(dump) = dump.as_ref().filter(|_| width.is_power_of_two() && height.is_power_of_two()) {
        let path = dump.join(format!("tex1_{width}x{height}_{laid_out:016X}_{number}_mip0.png"));
        let (wide, high) = (width * *scale, height * *scale);
        let mut scaled = Vec::with_capacity((wide * high * 4) as usize);
        for y in 0..high {
            for x in 0..wide {
                scaled.extend_from_slice(&texels[((y / *scale) * width + x / *scale) as usize]);
            }
        }
        let written = std::fs::create_dir_all(dump).and_then(|()| std::fs::File::create(&path)).map_err(|error| error.to_string()).and_then(|file| {
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), wide, high);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().and_then(|mut writer| writer.write_image_data(&scaled)).map_err(|error| error.to_string())
        });
        if let Err(error) = written {
            log::warn!("could not save {}, {error}", path.display());
        }
    }
}

/// does ZAKURO_TEXTURE_HASHES or ZAKURO_DUMP_TEXTURES ask for textures
pub(crate) fn recording() -> bool {
    static RECORDING: OnceLock<bool> = OnceLock::new();
    *RECORDING.get_or_init(|| std::env::var_os("ZAKURO_TEXTURE_HASHES").is_some() || std::env::var_os("ZAKURO_DUMP_TEXTURES").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CityHash64 of (i * 31 + 7) & 0xFF for i below each length, from
    /// Azahar's own cityhash.cpp
    const CITY: [(usize, u64); 13] = [
        (0, 0x9AE16A3B2F90404F),
        (1, 0x57821EFDEE1B7472),
        (4, 0xDCF15D9B38B260FC),
        (8, 0xD14693440D28F69A),
        (16, 0xD9B28EC31BE83978),
        (17, 0xFFB7CD799A150D69),
        (33, 0x37BD955848865317),
        (64, 0x98F31C3485EFCAFD),
        (65, 0xDFAC987FBCCBC482),
        (128, 0xD44ACA4DD8FF4E3B),
        (255, 0xA11961986B66AB6A),
        (1000, 0x13763B9280A42CA3),
        (4096, 0xA90603EB23A61B29),
    ];

    #[test]
    fn cityhash_is_the_one_citra_has() {
        for (length, expected) in CITY {
            let data: Vec<u8> = (0..length).map(|i| (i * 31 + 7) as u8).collect();
            assert_eq!(cityhasher::hash::<u64>(&data), expected, "length {length}");
        }
    }

    /// width, height, format and the hashes by bytes and as Citra uploaded
    /// the texture, from Azahar's own texture_codec.h over the bytes of
    /// next_byte, taken in this order
    const TEXTURES: [(u32, u32, u32, u64, u64); 42] = [
        (8, 8, 0, 0x8BB17B66492BC46A, 0xF324964DBD8408A5),
        (8, 8, 1, 0xDBED6FE1B7A74F77, 0x18AF200D2597A12B),
        (8, 8, 2, 0x98C90418F415DA53, 0x23520AA21D30E35A),
        (8, 8, 3, 0xA1BD1D61F630379E, 0x8A468A8119B4DFB2),
        (8, 8, 4, 0x1AA2294C24AABCD9, 0x4607B7E19DBE3736),
        (8, 8, 5, 0xA64B3E382A24B6DF, 0x48BA0CC01C307202),
        (8, 8, 6, 0xB5EEB15FC80301EF, 0x94E1728B088F966C),
        (8, 8, 7, 0x5B6BEF453EDCAC54, 0x5E30125B092B33BE),
        (8, 8, 8, 0x89377ECFE49531C6, 0x38A882BAAD3B9DC1),
        (8, 8, 9, 0xDD5C3642F318AD01, 0x6E3F35968C3F19E9),
        (8, 8, 10, 0x3383F7012DF294E0, 0xD7E2A5039D44C5C6),
        (8, 8, 11, 0x4E831EFF3CCAFDD1, 0xC467D3569A74628F),
        (8, 8, 12, 0xE1E3ED57109FEA36, 0x7AD1CA168583DBFF),
        (8, 8, 13, 0x86769F4B9D60AD30, 0x8106D67CF8D2E829),
        (16, 16, 0, 0x21A5627C2EB1619B, 0x02B794371ECB6D0A),
        (16, 16, 1, 0x3D77FECBD30DB4BE, 0xCB9FB9CC1043EC1D),
        (16, 16, 2, 0x68968A6488E17F90, 0xD30E264A46C63AB7),
        (16, 16, 3, 0xA9295919A8A9C634, 0x1E3513434C05D028),
        (16, 16, 4, 0xCAD7CE4D553C1916, 0x142CEA1B09D61039),
        (16, 16, 5, 0xF8C69C3726BACCA6, 0xF79AE966A19480A6),
        (16, 16, 6, 0xA755B0F722FACB70, 0xC103363A239377FF),
        (16, 16, 7, 0x645B48B285C3774D, 0x3D2D15E381E46631),
        (16, 16, 8, 0xB8B3026757913A70, 0x5E7890B677912C1D),
        (16, 16, 9, 0x2A5D7B0A89F42671, 0xCFB0026A0873F9E9),
        (16, 16, 10, 0x1B01BE1D2F9C2F59, 0x586EF38CA8D614FA),
        (16, 16, 11, 0x4E35339313C321D4, 0xE9AA5DEB736B70ED),
        (16, 16, 12, 0x118639A46AA8CC6E, 0xE3F0186C46FEE91A),
        (16, 16, 13, 0xFBFA22790B2548CB, 0x2BF9E1C0F5BECFC1),
        (32, 8, 0, 0x324991634D90FF20, 0xCD938121C2E1F97A),
        (32, 8, 1, 0xAC15CE902950D25A, 0xE0CBF0F813F78D1E),
        (32, 8, 2, 0x28415277F1039B67, 0x36DE06BA1194DEF8),
        (32, 8, 3, 0xBC77B4AECF34E420, 0x556CDE1A6949D5FE),
        (32, 8, 4, 0x1E58418D8D8D0DB2, 0xE85327E83376678F),
        (32, 8, 5, 0x7A56F5F9291BF4B5, 0xB5731ECA56BD5F85),
        (32, 8, 6, 0x2A3F4DC3AA49F3B3, 0x1A88B43B74984F58),
        (32, 8, 7, 0x9043055FDDC7B036, 0x1B9E40EBE85DE74B),
        (32, 8, 8, 0x4F338D78BD3188E5, 0xF180DFF3A13E69C8),
        (32, 8, 9, 0x34C44BDD48D4B2A3, 0x5B3A1B025942B1DA),
        (32, 8, 10, 0x75822D9D71AD1997, 0xFAB1D1DC77748E21),
        (32, 8, 11, 0xF9C1C8F4923D0082, 0x24EF5BF6B8B60B22),
        (32, 8, 12, 0x409CB27235DF421A, 0xB16D6418B78D96BA),
        (32, 8, 13, 0x8435AD8FCD1517DB, 0xF6F414D0595328D2),
    ];

    /// xorshift64*, the bytes the textures above hold
    fn next_byte(state: &mut u64) -> u8 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
    }

    #[test]
    fn every_format_hashes_as_in_citra() {
        let mut state = 0x243F_6A88_85A3_08D3;
        let mut rows = Vec::new();
        for (width, height, number, bytes, laid_out) in TEXTURES {
            let format = TextureFormat::from_raw(number);
            let size = (width * height * format.bits_per_pixel() / 8) as usize;
            let data: Vec<u8> = (0..size).map(|_| next_byte(&mut state)).collect();
            assert_eq!(hash(Hashing::Bytes, &data, format, width, height, &mut rows), Some(bytes), "{width}x{height} {format:?} by bytes");
            assert_eq!(hash(Hashing::Rows, &data, format, width, height, &mut rows), Some(laid_out), "{width}x{height} {format:?} laid out");
        }
    }

    #[test]
    fn a_name_gives_its_hash_whatever_follows() {
        assert_eq!(name_hash("tex1_256x128_00AB12CD34EF5678_13"), Some(0x00AB_12CD_34EF_5678));
        assert_eq!(name_hash("tex1_256x128_00ab12cd34ef5678_13_mip0"), Some(0x00AB_12CD_34EF_5678));
        assert_eq!(name_hash("tex1_8x8_1F_0anything"), Some(0x1F));
        assert_eq!(name_hash("tex1_8x8_1F"), None);
        assert_eq!(name_hash("tex1_8x8__0"), None);
        assert_eq!(name_hash("tex2_8x8_1F_0"), None);
        assert_eq!(name_hash("tex1_8_1F_0"), None);
        assert_eq!(name_hash("tex1_8x8_10000000000000000_0"), None);
    }

    #[test]
    fn pack_json_takes_comments_and_fills_in_what_it_lacks() {
        let text = "\u{feff}{ // made by hand\n \"options\": { \"use_new_hash\": false, /* \"flip_png_files\": true */ \"skip_mipmap\": true },\n \"textures\": { \"0x00000000000000AB\": \"ui/a.png\", \"cd\": [\"b.png\", \"c\\\\d.png\"], \"no\": \"e.png\", \"note\": \"// not a comment\" } }";
        let config = Config::parse(text).unwrap();
        assert_eq!(config.hashing, Hashing::Rows);
        assert!(config.upright);
        assert_eq!(config.mapped["a.png"], vec![0xAB]);
        assert_eq!(config.mapped["b.png"], vec![0xCD]);
        assert_eq!(config.mapped["d.png"], vec![0xCD]);
        assert!(!config.mapped.contains_key("e.png"));
        assert!(Config::parse("{\"options\": {\"flip_png_files\": false}}").is_ok_and(|config| config.hashing == Hashing::Bytes && !config.upright));
        assert!(Config::parse("{ nope").is_err());
    }

    fn write_png(path: &Path, width: u32, height: u32, texels: &[u8]) {
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(texels).unwrap();
    }

    #[test]
    fn bulk_etc_matches_scalar_including_out_of_range_differentials() {
        let mut seed = 12345678u32;
        for format in [TextureFormat::Etc1, TextureFormat::Etc1A4] {
            let bytes: Vec<_> = (0..(64 * 128 * format.bits_per_pixel() / 8)).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            }).collect();
            let mut out = vec![0; 64 * 128 * 4];
            untile_etc1::<false>(&bytes, &mut out, (64, 128), format == TextureFormat::Etc1A4);
            for (i, pixel) in out.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(*pixel, crate::texture::sample_texel(&bytes, format, 64, i as u32 % 64, i as u32 / 64));
            }
        }
    }

    #[test]
    fn replacement_hash_rows_match_scalar_for_both_etc_layouts_and_greyscale() {
        use TextureFormat::*;
        let mut seed = 1784;
        let (w, h) = (48, 80);
        for format in [Etc1, Etc1A4, La8, La4, L8, L4, A8, A4] {
            let mut src: Vec<_> = (0..w*h*format.bits_per_pixel()/8).map(|_| next_byte(&mut seed)).collect();
            let mut reference = vec![0; (w*h*4) as usize];
            if matches!(format, Etc1 | Etc1A4) {
                let alpha = format == Etc1A4;
                untile_etc1_scalar::<true>(&src, &mut reference, (w as usize, h as usize), alpha);
                let mut actual = Vec::new();
                citra_rows(&src, format, w, h, &mut actual).unwrap();
                assert_eq!(actual, reference);
                let mut pixels = vec![[0;4]; (w*h) as usize];
                untile_etc1::<false>(&src, pixels.as_flattened_mut(), (w as usize, h as usize), alpha);
                assert!(!reuse_rows(&src, format, w, h, &pixels, &mut actual));
                // Force differential mode with both endpoints in range.
                let n = if alpha { 16 } else { 8 };
                for block in src.chunks_exact_mut(n) {
                    block[n-4] |= 2;
                    for c in &mut block[n-3..] { *c = (*c & 0x7f) | 0x40; }
                }
            }
            let pixels: Vec<_> = (0..w*h).map(|i| crate::texture::sample_texel(&src, format, w, i%w, i/w)).collect();
            let mut actual = Vec::new();
            assert!(reuse_rows(&src, format, w, h, &pixels, &mut actual));
            citra_rows(&src, format, w, h, &mut reference).unwrap();
            assert_eq!(actual, reference);
        }
    }

    #[test]
    fn scene_requests_displace_only_unused_predictions_and_do_not_record_draws() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-scene-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = [91; 256];
        let id = texture_id(&src);
        for (key, rgba) in [(0xaa, [20, 0, 0, 255]), (id, [70, 30, 10, 255])] {
            write_png(&dir.join(format!("tex1_8x8_{key:016X}_0.png")), 8, 8, &rgba.repeat(64));
        }
        let mut pack = Pack::open_with(&dir, &Rules { exclude: vec![], prewarm: true }).unwrap();
        pack.anticipate(&[], 8, |_| {});
        let history = pack.history.as_ref().unwrap();
        let old = &pack.materials[&0xaa];
        let budget = old.estimate(8).unwrap();
        let plan = history.plan.clone();
        let start = || {
            let mut q = plan.lock().unwrap();
            q.running = true; // run the worker synchronously
        };
        start();
        {
            let mut q = plan.lock().unwrap();
            q.remaining = budget;
            q.jobs.push_back(Arc::downgrade(old));
        }
        Plan::run(plan.clone());
        assert!(matches!(*old.state.lock().unwrap(), State::Ahead { .. }));
        assert_eq!(pack.predict(&src, TextureFormat::Rgba8, 8, 8), Some(id));
        start();
        pack.prioritize(&[id, id, 0xbb]);
        Plan::run(plan.clone());
        assert!(matches!(*old.state.lock().unwrap(), State::OnDisk));
        let active = &pack.materials[&id];
        assert!(matches!(*active.state.lock().unwrap(), State::Ahead { .. }));
        assert_eq!(pack.counts(), (2, 0));
        assert!(history.seen.lock().unwrap().1.is_empty());
        let draw = pack.find(&src, TextureFormat::Rgba8, 8, 8, &mut Vec::new()).unwrap();
        assert_eq!(draw.picture(8).unwrap().texels[..4], [70, 30, 10, 255]);
        start();
        pack.prioritize(&[0xaa]);
        Plan::run(plan.clone());
        assert!(matches!(*active.state.lock().unwrap(), State::Ahead { .. }));
        start();
        draw.release();
        Plan::run(plan.clone());
        assert!(matches!(*old.state.lock().unwrap(), State::Ahead { .. }));
        assert_eq!(history.seen.lock().unwrap().1, [id]);
        assert_eq!(pack.counts(), (2, 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_hint_does_not_displace_party_or_duplicate_a_job() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for key in [1, 2, 3] {
            write_png(&dir.join(format!("tex1_8x8_{key:016X}_0.png")), 8, 8, &[70, 30, 10, 255].repeat(64));
        }
        let mut pack = Pack::open_with(&dir, &Rules { exclude: vec![], prewarm: true }).unwrap();
        pack.anticipate(&[], 8, |_| {});
        let history = pack.history.as_ref().unwrap();
        let plan = &history.plan;
        let budget = pack.materials[&1].estimate(8).unwrap();
        {
            let mut q = plan.lock().unwrap();
            q.remaining = budget * 2;
            q.running = true;
        }
        pack.prioritize(&[1]);
        pack.preview_file(&[2, 2, 9]);
        pack.preview_file(&[2]);
        assert_eq!(plan.lock().unwrap().jobs.len(), 2);
        Plan::run(plan.clone());
        plan.lock().unwrap().running = true;
        pack.preview_file(&[3]);
        Plan::run(plan.clone());
        let ready = |key| matches!(*pack.materials[&key].state.lock().unwrap(), State::Ahead { .. });
        assert!(ready(1) && !ready(2) && ready(3));
        assert_eq!(pack.counts(), (3, 0));
        assert!(history.seen.lock().unwrap().1.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dialogue_layers_borrow_menu_space_then_restore_it_without_losing_the_party() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-dialogue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for key in 1..=5 {
            write_png(&dir.join(format!("tex1_8x8_{key:016X}_0.png")), 8, 8, &[key as u8, 60, 90, 255].repeat(64));
        }
        let mut pack = Pack::open_with(&dir, &Rules { exclude: vec![], prewarm: true }).unwrap();
        pack.anticipate(&[], 8, |_| {});
        let plan = &pack.history.as_ref().unwrap().plan;
        let budget = pack.materials[&1].estimate(8).unwrap();
        let start = || plan.lock().unwrap().running = true;
        let ready = |key| matches!(*pack.materials[&key].state.lock().unwrap(), State::Ahead { .. });
        start();
        plan.lock().unwrap().remaining = budget * 3;
        // Only one of the three party entries is a distinct mounted image.
        pack.prioritize_scene(&[9, 1, 1, 2, 3], 3);
        Plan::run(plan.clone());
        assert!(ready(1) && ready(2) && ready(3));
        // A deployed portrait followed by an unused portrait is a
        // battle load. Its command sheets must survive the burst.
        start();
        pack.preview_layer(&[1]);
        pack.preview_layer(&[4]);
        Plan::run(plan.clone());
        assert!(ready(1) && ready(2) && ready(3) && !ready(4));
        // The next prediction must allow an unrelated scene to borrow
        // the same space again, even with an unchanged party.
        start();
        pack.prioritize_scene(&[9, 1, 1, 2, 3], 3);
        for layer in [4, 5] {
            start();
            pack.preview_layer(&[layer]);
            Plan::run(plan.clone());
        }
        assert!(ready(1) && ready(4) && ready(5));
        assert!(!ready(2) && !ready(3));
        assert_eq!(pack.counts(), (5, 0));
        start();
        for layer in [4, 5] {
            let m = &pack.materials[&layer];
            assert_eq!(m.picture(8).unwrap().texels[0], layer as u8);
            m.release();
        }
        Plan::run(plan.clone());
        assert!(ready(1) && ready(2) && ready(3));
        assert_eq!(plan.lock().unwrap().remaining, 0);
        assert_eq!(pack.counts(), (5, 2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn warm_portraits_leave_room_for_two_incoming_dialogue_layers() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-warm-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for key in 1..=5 {
            let w = if key == 2 { 16 } else { 8 };
            write_png(&dir.join(format!("tex1_{w}x{w}_{key:016X}_0.png")), w, w,
                &[key as u8, 10, 20, 255].repeat((w * w) as usize));
        }
        let mut pack = Pack::open_with(&dir, &Rules { exclude: vec![], prewarm: true }).unwrap();
        pack.anticipate(&[], 16, |_| {});
        let plan = &pack.history.as_ref().unwrap().plan;
        let size = |key| pack.materials[&key].estimate(16).unwrap();
        let ready = |key| matches!(*pack.materials[&key].state.lock().unwrap(), State::Ahead { .. });
        {
            let mut q = plan.lock().unwrap();
            q.remaining = size(1) + size(2);
            q.running = true;
        }
        pack.prioritize_scene(&[1, 2, 3], 2);
        Plan::run(plan.clone());
        assert!(ready(1) && ready(2) && !ready(3));
        for layer in [4, 5] {
            plan.lock().unwrap().running = true;
            pack.preview_layer(&[layer]);
            Plan::run(plan.clone());
        }
        assert!(ready(1) && !ready(2) && ready(3) && ready(4) && ready(5));
        assert_eq!(plan.lock().unwrap().remaining, size(2) - 3 * size(1));
        assert_eq!(pack.counts(), (5, 0));
        assert!(pack.history.as_ref().unwrap().seen.lock().unwrap().1.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn blocked_portrait_keeps_ready_layers_and_unused_predictions() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for key in [1, 2, 3] {
            let w = if key == 3 { 16 } else { 8 };
            write_png(&dir.join(format!("tex1_{w}x8_{key:016X}_0.png")), w, 8, &[30, 60, 90, 255].repeat(w as usize * 8));
        }
        let mut pack = Pack::open_with(&dir, &Rules { exclude: vec![], prewarm: true }).unwrap();
        pack.anticipate(&[], 16, |_| {});
        let plan = &pack.history.as_ref().unwrap().plan;
        let budget = pack.materials[&1].estimate(16).unwrap();
        {
            let mut q = plan.lock().unwrap();
            q.remaining = budget;
            q.running = true;
            q.jobs.push_back(Arc::downgrade(&pack.materials[&1]));
        }
        let ready = |key| matches!(*pack.materials[&key].state.lock().unwrap(), State::Ahead { .. });
        Plan::run(plan.clone());
        assert!(ready(1) && !ready(3));
        plan.lock().unwrap().running = true;
        pack.prioritize(&[3]);
        Plan::run(plan.clone());
        assert!(ready(1) && !ready(3));
        plan.lock().unwrap().running = true;
        pack.preview_layer(&[1]);
        pack.preview_layer(&[2]);
        Plan::run(plan.clone());
        assert!(ready(1) && !ready(2));
        for _ in 0..3 {
            pack.advance_preview();
            assert!(ready(1));
        }
        plan.lock().unwrap().running = true;
        pack.advance_preview();
        Plan::run(plan.clone());
        assert!(ready(2) && !ready(1));
        assert_eq!(pack.counts(), (3, 0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preload_respects_budget_decoding_counts_and_scale() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-ahead-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pixels = [17, 23, 31, 255].repeat(64);
        write_png(&dir.join("tex1_8x8_00000000000000AA_0.png"), 8, 8, &pixels);
        let rules = Rules { exclude: vec![], prewarm: true };
        let pack = Pack::open_with(&dir, &rules).unwrap();
        let m = &pack.materials[&0xaa];
        let budget = m.estimate(8).unwrap();
        let plan = Arc::new(Mutex::new(Plan {
            jobs: [Arc::downgrade(m)].into(), kept: 8, remaining: budget - 1, running: true, ..Default::default()
        }));
        Plan::run(plan.clone());
        assert!(matches!(*m.state.lock().unwrap(), State::OnDisk));
        assert_eq!(plan.lock().unwrap().jobs.len(), 1);
        plan.lock().unwrap().remaining += 1;
        Plan::run(plan.clone());
        assert_eq!(plan.lock().unwrap().remaining, 0);
        assert!(matches!(*m.state.lock().unwrap(), State::Ahead { .. }));
        assert_eq!(pack.counts(), (1, 0));
        let ready = plan.lock().unwrap().ready.pop_front().unwrap();
        let picture = m.picture(8).unwrap();
        assert!(Arc::ptr_eq(&ready.upgrade().unwrap(), &picture));
        assert_eq!(&picture.texels[..256], pixels);
        assert_eq!(pack.counts(), (1, 1));
        m.release();
        drop(picture);
        assert!(ready.upgrade().is_none());
        assert_eq!(plan.lock().unwrap().remaining, budget);
        assert_eq!(m.picture(4).unwrap().width, 4);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn excluded_directories_do_not_win_and_first_draw_is_ready() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-prewarm-{}", std::process::id()));
        for (name, id) in [("Backgrounds", "AA"), ("UI/Font", "BB"), ("UI/Font Icons", "AA")] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            write_png(&dir.join(format!("{name}/tex1_8x8_00000000000000{id}_0.png")), 1, 1, &[7, 8, 9, 255]);
        }
        let rules = Rules { exclude: vec!["backgrounds".into(), "FONT".into()], prewarm: true };
        let pack = Pack::open_with(&dir, &rules).unwrap();
        assert_eq!(pack.materials.len(), 1);
        let chosen = &pack.materials[&0xaa];
        assert!(chosen.path.starts_with(dir.join("UI/Font Icons")));
        assert_eq!(&chosen.picture(8).unwrap().texels[..4], &[7, 8, 9, 255]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pack_takes_the_first_of_a_hash_and_leaves_out_what_it_cannot_read() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("UI/PAL")).unwrap();
        let texel = [9, 8, 7, 255];
        for name in [
            "UI/tex1_8x8_00000000000000AA_13_mip0.png",
            "UI/tex1_8x8_00000000000000AA_13.png",
            "UI/PAL/tex1_8x8_00000000000000AA_13.png",
            "UI/tex1_8x8_00000000000000BB_0.norm.png",
            "UI/tex1_8x8_00000000000000CC_0.PNG",
            "UI/tex1_8x8_00000000000000DD_0.dds",
            "mapped.png",
        ] {
            write_png(&dir.join(name), 1, 1, &texel);
        }
        std::fs::write(dir.join("pack.json"), "{\"options\": {\"use_new_hash\": true}, \"textures\": {\"EE\": \"x/mapped.png\"}}").unwrap();
        let pack = Pack::open(&dir).unwrap();
        assert_eq!(pack.hashing, Hashing::Bytes);
        let mut hashes: Vec<u64> = pack.materials.keys().copied().collect();
        hashes.sort();
        assert_eq!(hashes, vec![0xAA, 0xCC, 0xEE]);
        assert!(pack.materials[&0xAA].path.ends_with("UI/PAL/tex1_8x8_00000000000000AA_13.png"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(Pack::open(&dir).is_none());
    }

    /// a pack put in w/ its title id's folder around it (how packs come) still gets its pack.json read,
    /// and a link back up doesn't get gone round
    #[test]
    fn a_pack_in_its_own_folders_finds_its_pack_json() {
        let dir = std::env::temp_dir().join(format!("zakuro-pack-nested-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("user/load/textures/0004000000033500");
        std::fs::create_dir_all(inner.join("UI")).unwrap();
        write_png(&inner.join("UI/tex1_8x8_00000000000000AA_13_mip0.png"), 1, 1, &[1, 2, 3, 255]);
        std::fs::write(inner.join("pack.json"), "{\"options\": {\"use_new_hash\": true, \"flip_png_files\": false}}").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, inner.join("UI/up")).unwrap();
        let pack = Pack::open(&dir).unwrap();
        assert_eq!(pack.hashing, Hashing::Bytes);
        assert!(pack.materials[&0xAA].flipped);
        assert_eq!(pack.materials.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// a pack whose pack.json asks for one hash finds pictures named for
    /// the other
    #[test]
    fn both_hashes_find_pictures() {
        let data: Vec<u8> = (0..256).map(|i| (i * 7 % 251) as u8).collect();
        let mut rows = Vec::new();
        let format = TextureFormat::Rgba8;
        let bytes = hash(Hashing::Bytes, &data, format, 8, 8, &mut rows).unwrap();
        let laid_out = hash(Hashing::Rows, &data, format, 8, 8, &mut rows).unwrap();
        let material =
            |hash| Arc::new(Material { decoded: AtomicBool::new(false), prewarm: false, hash, path: PathBuf::new(), flipped: false, state: Mutex::new(State::OnDisk) });
        for hashing in [Hashing::Bytes, Hashing::Rows] {
            for named in [bytes, laid_out] {
                let pack = Pack { hashing, history: None, materials: HashMap::from([(named, material(named))]) };
                assert_eq!(pack.find(&data, format, 8, 8, &mut rows).map(|found| found.hash), Some(named));
            }
        }
    }

    /// a picture dropped while it's being read gets dropped once read, and one wanted again meanwhile is kept
    #[test]
    fn a_picture_let_go_of_while_read_is_not_kept() {
        let path = std::env::temp_dir().join(format!("zakuro-material-{}.png", std::process::id()));
        write_png(&path, 1, 1, &[1, 2, 3, 255]);
        let material =
            Material { decoded: AtomicBool::new(false), prewarm: false, hash: 1, path: path.clone(), flipped: false, state: Mutex::new(State::Reading { wanted: true }) };
        material.release();
        material.read(4096);
        assert!(matches!(*material.state.lock().unwrap(), State::OnDisk));
        *material.state.lock().unwrap() = State::Reading { wanted: true };
        material.read(4096);
        assert!(matches!(*material.state.lock().unwrap(), State::Read(_)));
        material.refuse();
        material.read(4096);
        assert!(matches!(*material.state.lock().unwrap(), State::Broken));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_picture_reads_upright_with_its_smaller_sizes() {
        let path = std::env::temp_dir().join(format!("zakuro-picture-{}.png", std::process::id()));
        // 3x2, the top row red, the bottom row blue
        let mut texels = Vec::new();
        for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
            for _ in 0..3 {
                texels.extend_from_slice(&color);
            }
        }
        write_png(&path, 3, 2, &texels);
        let upright = read_png(&path, false, 4096).unwrap();
        assert_eq!((upright.width, upright.height), (3, 2));
        assert_eq!(&upright.texels[..4], &[255, 0, 0, 255]);
        assert_eq!(upright.levels, vec![Level { offset: 0, width: 3, height: 2 }, Level { offset: 24, width: 1, height: 1 }]);
        assert_eq!(&upright.texels[24..28], &[128, 0, 128, 255]);
        assert_eq!(upright.texels.len(), 28);
        let flipped = read_png(&path, true, 4096).unwrap();
        assert_eq!(&flipped.texels[..4], &[0, 0, 255, 255]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn packed_mips_round_channels_independently_at_every_alpha() {
        for a in 0..=255 {
            let mut pixels = [[255, 3, 0, a], [255, 17, 128, a], [255, 124, 33, a], [254, 250, 0, a]].concat();
            halve(&mut pixels, Level { offset: 0, width: 2, height: 2 });
            assert_eq!(&pixels[16..], &[255, 99, 40, a]);
        }
    }

    /// the clear black around what shows doesn't darken its edges in the smaller sizes
    #[test]
    fn clear_texels_do_not_darken_the_smaller_sizes() {
        let mut texels = [[255, 255, 255, 255], [0, 0, 0, 0], [255, 255, 255, 255], [0, 0, 0, 0]].concat();
        let level = halve(&mut texels, Level { offset: 0, width: 2, height: 2 });
        assert_eq!(level, Level { offset: 16, width: 1, height: 1 });
        assert_eq!(&texels[16..], &[255, 255, 255, 128]);
    }

    /// a picture past the size kept gets halved down to it b4 its smaller sizes are made
    #[test]
    fn a_huge_picture_is_halved_to_the_size_kept() {
        let path = std::env::temp_dir().join(format!("zakuro-huge-{}.png", std::process::id()));
        write_png(&path, 8192, 2, &vec![200; 8192 * 2 * 4]);
        let picture = read_png(&path, false, 4096).unwrap();
        assert_eq!((picture.width, picture.height), (4096, 1));
        assert_eq!(picture.levels[0], Level { offset: 0, width: 4096, height: 1 });
        assert_eq!(picture.levels.last().map(|level| (level.width, level.height)), Some((1, 1)));
        assert_eq!(&picture.texels[..4], &[200; 4]);
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn exact_components_only() {
    let mut rules = Rules { exclude: vec!["Backgrounds".into(), "Font".into()], prewarm: true };
    assert!(rules.validate().is_ok());
    assert!(rules.excludes("BACKGROUNDS") && rules.excludes("font"));
    assert!(!rules.excludes("Font Icons"));
    rules.exclude.push("../Font".into());
    assert!(rules.validate().is_err());
}
