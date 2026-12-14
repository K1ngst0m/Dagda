//! Recomp Achievements uses port events. Only poll guest RAM while a launcher
//! or the SDK's standalone Test Mode is present. Never write to the save.
use crate::{
    game::{Game, Page},
    Options,
};
use std::ffi::{c_char, c_int, c_void, CStr};
use zakuro_core::memory::Memory;

type Reader = unsafe extern "C" fn(u32, *mut u8, u32, *mut c_void) -> u32;
unsafe extern "C" {
    fn rl_ach_set_info(id: *const c_char, version: *const c_char);
    fn rl_ach_init(console: *const c_char, reader: Option<Reader>, data: *mut c_void) -> c_int;
    fn rl_ach_frame();
    fn rl_ach_save_loaded();
    fn rl_ach_event(name: *const c_char);
    fn rl_ach_casual(reason: *const c_char);
    fn rl_ach_shutdown();
}

pub struct Session {
    tracker: Tracker,
    modified: bool,
}

impl Session {
    pub fn start(options: &Options) -> Option<Self> {
        let set = |key| std::env::var_os(key).is_some_and(|s| !s.is_empty());
        let launcher = set("RL_SESSION");
        // A replay must never reach a player's profile, even if the process
        // inherited a launcher session and Test Mode was requested as well.
        if options.verify
            || (launcher && (options.headless || options.replay.is_some()))
            || (!launcher && !set("RL_ACH_TEST"))
        {
            return None;
        }
        let version = concat!(env!("CARGO_PKG_VERSION"), "\0");
        // The SDK is process-global. run_with owns it on the main thread,
        // across soft restarts. All strings have static storage, no callbacks.
        unsafe {
            rl_ach_set_info(c"dagda".as_ptr(), version.as_ptr().cast());
            rl_ach_init(c"".as_ptr(), None, std::ptr::null_mut());
            if cfg!(debug_assertions)
                || options.clock.is_some()
                || options.trace
                || options.frames.is_some()
                || options.replay.is_some()
            {
                rl_ach_casual(c"debug".as_ptr());
            }
        }
        Some(Self {
            tracker: Tracker::default(),
            modified: false,
        })
    }

    pub fn boot(&mut self, modified: bool) {
        self.tracker.reset();
        if modified && !self.modified {
            unsafe { rl_ach_casual(c"mods".as_ptr()) };
            self.modified = true;
        }
    }

    pub fn tick(&mut self, m: &Memory, game: &Game) {
        unsafe { rl_ach_frame() };
        let view = game.view;
        // Load mode 9 is the successful read, after the confirmation and
        // archive access. A cursor over a slot (mode 4) isn't a load.
        if self.tracker.loading(view.page, view.mode) {
            unsafe { rl_ach_save_loaded() };
        }
        if view.page == Page::Load && view.mode == 9 {
            // The live record briefly becomes a level-one placeholder as
            // the title scene retires. Keep the selected slot's cycle until
            // the first gameplay screen, without comparing the rest of it.
            self.tracker.clear_cycle = game
                .slots
                .get(view.row as usize)
                .and_then(Option::as_ref)
                .filter(|s| s.valid && s.clear_data)
                .map(|s| s.cycle);
        }
        if self.tracker.suspended(view.page, game.file_busy) {
            return;
        }
        let current = Progress::read(m).map(|mut p| {
            p.whisper = view.page == Page::Whisper;
            p
        });
        self.tracker
            .observe(current, |name| unsafe { rl_ach_event(name.as_ptr()) });
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { rl_ach_shutdown() };
    }
}

// No names or display strings. The quest log's Done flag is independent of
// new mail, accepting a job, the intermediate goal and the thank-you note.
#[derive(Default, Clone, Copy)]
struct Progress {
    root: u32,
    quests: [u64; 3],
    training: bool,
    whisper: bool,
    level: u16,
    cycle: u16,
    clear: bool,
    endings: u32,
    story: u32,
    fusions: u16,
    registered: u16,
    explored: u32,
    skills: [u16; 8],
    ranks: [u8; 8],
}

impl Progress {
    fn read(m: &Memory) -> Option<Self> {
        let root = m.plain_read32(0x57f69c)?;
        if !(0x100000..=0x40000000).contains(&root) || root & 3 != 0 {
            return None;
        }
        Self::decode(root, |offset| m.plain_read32(root + offset))
    }

    fn decode(root: u32, read: impl Fn(u32) -> Option<u32>) -> Option<Self> {
        let level = (read(0xf0)? >> 16) as u16;
        if !(1..=999).contains(&level) || read(0xac)? as u16 == 0 {
            return None;
        }
        let mut s = Self {
            root,
            level,
            cycle: (read(0x64)? >> 16) as u16,
            clear: (read(0x4c)? >> 8) as u8 == 1,
            // Persistent ending history (flags 0x4c0..0x4c3). The last
            // quest itself completes well before the final battle.
            endings: read(0x5558 + 0x98)? & 15,
            story: read(0x5558 + 0x30)?,
            fusions: (read(0x212f0)? >> 16) as u16,
            ..Default::default()
        };
        for id in (1..=24).chain(101..=158) {
            if id == 116 {
                continue;
            }
            let flags = read(0x57f8 + 4 * id as u32)?;
            if matches!(id, 112 | 124 | 136 | 151) && flags & 2 != 0 {
                s.training = true;
            }
            if flags & 8 != 0 {
                s.quests[id / 64] |= 1 << (id % 64);
            }
        }
        // Tokyo has 10 x 14 discovery cells. The high bits are padding.
        for offset in [0, 4, 8, 12] {
            s.explored += read(0x4c24 + offset)?.count_ones();
        }
        s.explored += (read(0x4c34)? & 0xfff).count_ones();
        for i in 0..8 {
            s.skills[i] = (read(0xc4 + (i as u32 / 2) * 4)? >> ((i % 2) * 16)) as u16;
            s.ranks[i] = (read(0xd4 + (i as u32 / 4) * 4)? >> ((i % 4) * 8)) as u8;
        }
        // The last USA v2 Compendium species is 666. Later IDs include the
        // second team and training copies (1019, 1020) whose registration
        // flags survive in the save even after the borrowed party is gone.
        // Use the Cathedral's registration bit, not the battle analysis bit.
        for id in 1..=666 {
            if read(0x5f40 + 80 * id)? & 0x20000 != 0 {
                s.registered += 1;
                if s.registered == 25 {
                    break;
                }
            }
        }
        Some(s)
    }

    fn done(&self, id: usize) -> bool {
        self.quests[id / 64] & (1 << (id % 64)) != 0
    }

    fn count(&self, ids: &[usize]) -> usize {
        ids.iter().filter(|&&id| self.done(id)).count()
    }
}

#[derive(Default)]
struct Tracker {
    last: Option<Progress>,
    loaded: bool,
    resuming: bool,
    clear_cycle: Option<u16>,
    training_level: Option<u16>,
    fired: std::collections::BTreeSet<&'static CStr>,
}

impl Tracker {
    fn reset(&mut self) {
        self.last = None;
        self.loaded = false;
        self.training_level = None;
        self.resuming = false;
        self.clear_cycle = None;
    }

    fn loading(&mut self, page: Page, mode: u8) -> bool {
        let success = page == Page::Load && mode == 9;
        let notify = success && !self.loaded;
        if matches!(page, Page::Title | Page::Load) {
            self.last = None;
        }
        if page == Page::Load {
            self.resuming = true;
            if mode != 9 {
                self.clear_cycle = None;
            }
        }
        self.loaded = success;
        notify
    }

    fn suspended(&mut self, page: Page, file_busy: bool) -> bool {
        // A preview temporarily copies other slots into live RAM. File
        // operations can continue under a confirmation or completion dialog.
        if file_busy || matches!(page, Page::Title | Page::Load | Page::Save) {
            self.training_level = None;
            self.last = None;
            return true;
        }
        self.resuming && page == Page::Hidden
    }

    fn observe(&mut self, next: Option<Progress>, mut emit: impl FnMut(&'static CStr)) {
        if self.resuming {
            let Some(p) = next else { return };
            self.resuming = false;
            self.last = Some(p);
            if self.clear_cycle.take().and_then(|c| c.checked_add(1)) == Some(p.cycle)
                && p.clear
                && self.fired.insert(c"new_cycle")
            {
                emit(c"new_cycle");
            }
            return;
        }
        let Some((a, b)) = self.last.zip(next) else {
            self.last = next;
            return;
        };
        self.last = next;
        if a.root != b.root {
            return;
        }
        let mut award = |name: &'static CStr| {
            if self.fired.insert(name) {
                emit(name);
            }
        };
        if a.cycle != b.cycle || (!a.clear && b.clear) {
            return;
        }
        for (id, name) in [
            (3, c"first_team"),
            (7, c"forest_peace"),
            (8, c"open_ark"),
            (10, c"first_defense"),
            (11, c"forest_blade"),
            (12, c"radar"),
            (14, c"second_defense"),
            (17, c"underground"),
            (18, c"barrier"),
            (15, c"divine_powers"),
            (22, c"mikado"),
            (23, c"armageddon"),
            (24, c"full_moon"),
        ] {
            if !a.done(id) && b.done(id) {
                award(name);
            }
        }
        if b.story & !a.story & (1 << 21) != 0 {
            award(c"judgment");
        }
        if b.endings & !a.endings != 0 {
            award(c"credits");
        }

        for (ids, needed, name) in [
            (&[104, 106, 110, 114, 135, 154][..], 3, c"easy_exams"),
            (&[120, 123, 130, 133, 138], 2, c"normal_exams"),
            (&[143, 149, 152, 153, 155], 1, c"hard_exam"),
            (&[112, 124, 136, 151], 1, c"training"),
            (&[112, 124, 136, 151], 4, c"all_training"),
            (&[102], 1, c"first_hunt"),
            (&[101, 117, 141], 3, c"neighbors"),
            (&[121, 131], 2, c"park_patrol"),
            (&[134, 139], 2, c"ikebukuro"),
            (&[127], 1, c"ghost_photo"),
            (&[156], 1, c"prosperity"),
        ] {
            if a.count(ids) < needed && b.count(ids) >= needed {
                award(name);
            }
        }
        // Only base-game challenges are populated above 100. Omit the gap
        // at 116 and all add-on content, even when the save has their bits.
        let sides = |s: Progress| (s.quests[1] >> 37).count_ones() + s.quests[2].count_ones();
        let (before, after) = (sides(a), sides(b));
        for (threshold, name) in [
            (1, c"first_request"),
            (10, c"ten_requests"),
            (30, c"thirty_requests"),
        ] {
            if before < threshold && after >= threshold {
                award(name);
            }
        }
        if a.explored < 20 && b.explored >= 20 {
            award(c"tokyo_map");
        }
        // A training battle lends a different protagonist. Compare against
        // the real level on entry, including XP gained as the party returns.
        // A real Whisper can arrive before the challenge is marked Done.
        if !a.training && b.training {
            self.training_level = Some(a.level);
        } else if !b.training {
            let before = if a.training {
                self.training_level.take()
            } else {
                Some(a.level)
            };
            if before.is_some_and(|level| level < 50) && b.level >= 50 {
                award(c"level_fifty");
            }
        }
        if a.fusions < b.fusions {
            award(c"fusion");
            if a.fusions < 10 && b.fusions >= 10 {
                award(c"ten_fusions");
            }
        }
        if a.registered < 25 && b.registered >= 25 {
            award(c"compendium");
        }
        if !a.whisper && !b.whisper {
            return;
        }
        if b.skills
            .iter()
            .any(|&id| id > 0 && id <= 400 && !a.skills.contains(&id))
        {
            award(c"new_skill");
        }
        if (0..8).any(|i| {
            b.skills[i] != 0
                && b.skills[i] == a.skills[i]
                && b.ranks[i] > a.ranks[i]
                && a.ranks[i] > 0
        }) {
            award(c"skill_rank");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(rows: &[(u32, u32)]) -> Progress {
        Progress::decode(0x8000000, |off| {
            Some(match off {
                0xf0 => 9 << 16,
                0xac => 60,
                _ => rows
                    .iter()
                    .find(|(id, _)| off == 0x57f8 + 4 * id)
                    .map_or(0, |r| r.1),
            })
        })
        .unwrap()
    }

    fn events(t: &mut Tracker, p: Progress) -> Vec<&'static CStr> {
        let mut out = Vec::new();
        t.observe(Some(p), |name| out.push(name));
        out
    }

    #[test]
    fn challenge_completion_ignores_mail_and_zero_rows() {
        let mut t = Tracker::default();
        for value in [0, 0x21, 0x23, 3, 0x263, 0x363, 0x80023] {
            assert!(events(&mut t, sample(&[(120, value), (116, 8), (351, 8)])).is_empty());
        }
        assert_eq!(
            events(&mut t, sample(&[(120, 0x8003d)])),
            [c"first_request"]
        );
        assert!(events(&mut t, sample(&[(120, 0x8001d)])).is_empty());
        // The two Normal damage exams have identical titles.
        let both = sample(&[(120, 0x8001d), (133, 0x8003d)]);
        assert_eq!(events(&mut t, both), [c"normal_exams"]);
        assert!(events(&mut t, both).is_empty());
        t.reset();
        events(&mut t, sample(&[]));
        assert!(events(&mut t, both).is_empty());
    }

    #[test]
    fn loading_is_a_baseline_and_can_be_cancelled() {
        let mut t = Tracker::default();
        let old = sample(&[]);
        let advanced = sample(&[(7, 0x21d), (8, 0x1d), (24, 0x3d)]);
        events(&mut t, old);
        assert!(!t.loading(Page::Load, 4));
        assert!(!t.loading(Page::Title, 0));
        assert!(!t.loading(Page::Load, 8));
        assert!(t.loading(Page::Load, 9));
        assert!(!t.loading(Page::Load, 9));
        assert!(events(&mut t, advanced).is_empty());
        assert!(!t.loading(Page::Field, 0));
        t.observe(None, |_| panic!());
        assert!(events(&mut t, advanced).is_empty());
        assert!(t.loading(Page::Load, 9));
        assert!(events(&mut t, old).is_empty());
        assert_eq!(
            events(&mut t, advanced),
            [c"forest_peace", c"open_ark", c"full_moon"]
        );
    }

    #[test]
    fn distinct_challenges_span_both_words_and_exclude_addons() {
        let mut t = Tracker::default();
        let mut rows = vec![(116, 8), (351, 8), (54, 8)];
        events(&mut t, sample(&rows));
        for (index, id) in (101..=158).rev().filter(|id| *id != 116).enumerate() {
            rows.push((id, 0x1d));
            let names = events(&mut t, sample(&rows));
            for (goal, name) in [
                (1, c"first_request"),
                (10, c"ten_requests"),
                (30, c"thirty_requests"),
            ] {
                assert_eq!(names.contains(&name), index + 1 == goal);
            }
        }
        assert_eq!(t.fired.len(), 14);
    }

    #[test]
    fn save_previews_are_not_gameplay_or_loads() {
        let mut t = Tracker::default();
        events(&mut t, sample(&[]));
        for mode in [0, 2, 3, 13, 15, 4] {
            assert!(!t.loading(Page::Save, mode));
            assert!(t.suspended(Page::Save, mode != 4));
            assert!(t.suspended(Page::Dialogue, true));
            assert!(t.last.is_none());
        }
        assert!(!t.loading(Page::Field, 0));
        assert!(!t.suspended(Page::Field, false));
        assert!(events(&mut t, sample(&[(24, 0x3d), (120, 0x3d)])).is_empty());
    }

    #[test]
    fn training_counts_the_mission_but_never_the_loaned_party() {
        let mut t = Tracker::default();
        let normal = sample(&[(112, 0x21)]);
        let mut borrowed = sample(&[(112, 0x23)]);
        borrowed.skills[0] = 103;
        borrowed.level = 50;
        events(&mut t, normal);
        assert!(events(&mut t, borrowed).is_empty());
        assert_eq!(
            events(&mut t, sample(&[(112, 0x8003d)])),
            [c"training", c"first_request"]
        );
    }

    #[test]
    fn training_rewards_count_only_after_the_real_party_returns() {
        let mut t = Tracker::default();
        let mut p = sample(&[(124, 0x21)]);
        p.level = 49;
        events(&mut t, p);
        p.training = true;
        p.level = 45;
        assert!(events(&mut t, p).is_empty());
        p.level = 50;
        assert!(events(&mut t, p).is_empty());
        p.training = false;
        assert_eq!(events(&mut t, p), [c"level_fifty"]);
    }

    #[test]
    fn borrowed_and_second_team_members_leave_persistent_flags() {
        let p = Progress::decode(0x8000000, |off| {
            Some(match off {
                0xf0 => 44 << 16,
                0xac => 250,
                0x5f40..=0x1ef40
                    if matches!(
                        (off - 0x5f40) / 80,
                        32 | 607 | 669 | 671 | 672 | 673 | 1019 | 1020
                    ) =>
                {
                    0x20000
                }
                _ => 0,
            })
        })
        .unwrap();
        assert_eq!(p.registered, 2);
    }

    #[test]
    fn only_a_whisper_can_award_protagonist_skills() {
        let mut t = Tracker::default();
        let mut p = sample(&[]);
        events(&mut t, p);
        p.skills[0] = 16;
        p.ranks[0] = 1;
        assert!(events(&mut t, p).is_empty());
        p.whisper = true;
        assert!(events(&mut t, p).is_empty());
        p.whisper = false;
        p.skills[1] = 33;
        p.ranks[0] += 1;
        assert_eq!(events(&mut t, p), [c"new_skill", c"skill_rank"]);
    }

    #[test]
    fn ending_history_and_restart_are_separate() {
        for ending in [1, 2, 4, 8] {
            let mut t = Tracker::default();
            let mut p = sample(&[(24, 0x3d)]);
            events(&mut t, p);
            p.endings = ending;
            assert_eq!(events(&mut t, p), [c"credits"]);
            p.clear = true;
            p.registered = 25;
            assert!(events(&mut t, p).is_empty());
            t.reset();
            assert!(t.loading(Page::Load, 9));
            t.clear_cycle = Some(p.cycle);
            assert!(!t.loading(Page::Hidden, 0));
            assert!(!t.loading(Page::Title, 0));
            p.cycle += 1;
            assert_eq!(events(&mut t, p), [c"new_cycle"]);
        }
    }

    #[test]
    fn map_padding_seen_demons_and_cancelled_fusion_do_not_count() {
        let p = Progress::decode(0x8000000, |off| {
            Some(match off {
                0xf0 => 10 << 16,
                0xac => 50,
                0x4c24 => 0x7ffff,
                0x4c34 => 0xfffff000,
                0x5f40..=0x1ef40 => 0x10000,
                _ => 0,
            })
        })
        .unwrap();
        assert_eq!((p.explored, p.registered), (19, 0));
        let mut t = Tracker::default();
        events(&mut t, p);
        assert!(events(&mut t, p).is_empty());
        let q = Progress {
            explored: 20,
            registered: 25,
            fusions: 1,
            ..p
        };
        assert_eq!(events(&mut t, q), [c"tokyo_map", c"fusion", c"compendium"]);
    }
}
