//! The live renderer keeps its current pack until a confirmed restart.
//! A cancelled picker, install or removal leaves the library untouched.
use super::{Direction, Menu, Page, Restart};
use crate::{
    i18n as t,
    mods::textures::{self, Library, Live, Staged},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

const PAGE_SIZE: usize = 8;
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Screen {
    Library,
    Source,
    Reading,
    Detail,
    Categories,
    Apply,
    Remove,
}
#[derive(Default)]
pub struct Manager {
    pub live: Live,
    original: Library,
    draft: Library,
    index: usize,
    offset: usize,
    update: bool,
    stage: Option<Staged>,
    pub picker: Option<super::Picker>,
    job: Option<Job>,
    count: usize,
}

struct Job {
    progress: Arc<AtomicUsize>,
    handle: thread::JoinHandle<std::result::Result<Staged, String>>,
}
impl Drop for Manager {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Manager {
    fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.progress.store(usize::MAX, Ordering::Relaxed);
            let _ = job.handle.join();
        }
    }
    fn reset(&mut self) {
        self.picker = None;
        self.stage = None;
        self.cancel();
        self.update = false;
        self.draft.clone_from(&self.original);
    }
    pub fn heading(&self, screen: Screen) -> String {
        use Screen::*;
        match screen {
            Library => t::TEXTURE_PACKS,
            Source if self.update => t::PACK_REPLACE,
            Source => t::PACK_INSTALL,
            Reading => t::PACK_PROGRESS,
            Detail => &self.draft.packs[self.index].name,
            Categories => t::PACK_CATEGORIES,
            Apply if self.stage.is_some() && self.update => t::PACK_UPDATE_ASK,
            Apply if self.stage.is_some() => t::PACK_PROMPT,
            Apply => t::PACK_CHANGE,
            Remove => t::PACK_REMOVE_ASK,
        }
        .into()
    }
    pub fn hint(&self, screen: Screen, row: usize) -> &'static str {
        use Screen::*;
        match screen {
            Library if self.draft.packs.is_empty() => t::PACK_PICK,
            Library => t::PACK_HELP,
            Source => t::PACK_PICK,
            Detail if row == 2 => t::PACK_PREWARM_HELP,
            Detail => t::PACK_HELP,
            Apply | Remove => t::RESTARTING_DISCARDS_UNSAVED_PROGRESS,
            _ => t::ENTER_SELECT_ESC_BACK_F1_RESUME,
        }
    }
    pub fn summary(&self, screen: Screen) -> Option<(String, String)> {
        if !matches!(
            screen,
            Screen::Detail | Screen::Apply | Screen::Remove | Screen::Categories
        ) {
            return None;
        }
        let pack = &self.draft.packs[self.index];
        let total: usize = pack.counts.values().sum();
        let size = if pack.bytes >= 1 << 30 {
            format!("{:.2} GiB", pack.bytes as f64 / (1u64 << 30) as f64)
        } else {
            format!("{:.1} MiB", pack.bytes as f64 / 1048576.)
        };
        let live = self.live.counts(pack);
        let right = if screen == Screen::Detail {
            if let Some((keys, n)) = live {
                format!("{} {keys}   {} {n}", t::PACK_INDEXED, t::PACK_LOADED)
            } else {
                size.clone()
            }
        } else {
            pack.name.clone()
        };
        let mut left = format!("{} {} / {total}", t::PACK_COUNT, pack.selected());
        if screen != Screen::Detail || live.is_some() {
            left.push_str(&format!("   {size}"))
        }
        Some((left, right))
    }
    pub fn rows(&self, screen: Screen) -> Vec<(String, String)> {
        use Screen::*;
        let row = |s: &str| (s.into(), String::new());
        let on = |b| if b { t::ON } else { t::OFF };
        match screen {
            Library => {
                let mut rows: Vec<_> = self
                    .draft
                    .packs
                    .iter()
                    .skip(self.offset)
                    .take(PAGE_SIZE)
                    .map(|entry| (entry.name.clone(), on(entry.enabled).into()))
                    .collect();
                rows.push(row(t::PACK_INSTALL));
                if self.offset + PAGE_SIZE < self.draft.packs.len() {
                    rows.push(row(t::NEXT_PAGE))
                }
                if self.offset > 0 {
                    rows.push(row(t::PREVIOUS_PAGE))
                }
                rows
            }
            Source => vec![row(t::PACK_ZIP), row(t::PACK_FOLDER)],
            Reading => vec![(t::CANCEL.into(), self.count.to_string())],
            Detail => {
                let pack = &self.draft.packs[self.index];
                let mut v = vec![
                    (t::PACK_ACTIVE.into(), on(pack.enabled).into()),
                    (
                        t::PACK_CATEGORIES.into(),
                        format!(
                            "{} / {}",
                            pack.counts
                                .keys()
                                .filter(|k| !pack.disabled.contains(*k))
                                .count(),
                            pack.counts.len()
                        ),
                    ),
                    (t::PACK_PREWARM.into(), on(pack.prewarm).into()),
                    (
                        t::APPLY_AND_RESTART.into(),
                        if self.draft != self.original {
                            t::PENDING.into()
                        } else {
                            String::new()
                        },
                    ),
                ];
                if self.stage.is_none() {
                    v.push(row(t::PACK_REPLACE));
                    v.push(row(t::PACK_REMOVE))
                }
                v
            }
            Categories => {
                let pack = &self.draft.packs[self.index];
                let mut rows: Vec<_> = pack
                    .counts
                    .iter()
                    .map(|(k, n)| {
                        (
                            format!("{}   ({n})", k.label()),
                            on(!pack.disabled.contains(k)).into(),
                        )
                    })
                    .collect();
                rows.push(row(t::PACK_DEFAULTS));
                rows.push(row(t::BACK));
                rows
            }
            Apply if self.stage.is_some() => vec![
                row(t::GO_BACK),
                row(t::APPLY_AND_RESTART),
                row(t::PACK_CATEGORIES),
            ],
            Apply | Remove => vec![
                row(t::GO_BACK),
                row(if screen == Remove {
                    t::PACK_REMOVE_RESTART
                } else {
                    t::APPLY_AND_RESTART
                }),
            ],
        }
    }
}

impl Menu {
    fn texture_page(&mut self, page: Screen, row: usize) {
        self.page = Page::Textures(page);
        self.row = row;
        self.touch();
    }
    pub fn open_textures(&mut self) -> bool {
        if self.replaying || self.isolated || self.busy || self.recovering || self.listening {
            return false;
        }
        if self.page == Page::Mods && self.mods.changed() {
            self.notice = t::PACK_PENDING.into();
            return false;
        }
        if !self.open {
            self.toggle()
        }
        self.textures.reset();
        match Library::read(&self.data) {
            Ok(lib) => {
                self.textures.original = lib.clone();
                self.textures.draft = lib;
                self.textures.offset = 0;
                self.notice.clear();
                self.texture_page(Screen::Library, 0);
                true
            }
            Err(e) => {
                self.notice = e.to_string();
                self.touch();
                false
            }
        }
    }
    pub fn accept_texture_drop(&mut self, source: PathBuf) -> bool {
        if self.isolated || self.busy || self.replaying || self.recovering || self.listening {
            return false;
        }
        let page = self.page;
        match page {
            Page::Textures(Screen::Library | Screen::Source) => (),
            Page::Main | Page::Mods if self.open_textures() => (),
            _ => return false,
        }
        self.import_textures(source);
        true
    }
    pub fn import_textures(&mut self, source: PathBuf) {
        if self.busy
            || self.replaying
            || self.isolated
            || self.recovering
            || self.textures.job.is_some()
        {
            return;
        }
        let data = self.data.clone();
        let progress = Arc::new(AtomicUsize::new(0));
        let signal = Arc::clone(&progress);
        let handle = thread::spawn(move || {
            textures::stage(&data, &source, |n| {
                signal.fetch_max(n, Ordering::Relaxed) != usize::MAX
            })
            .map_err(|e| e.to_string())
        });
        self.notice.clear();
        self.textures.count = 0;
        self.textures.job = Some(Job { progress, handle });
        self.texture_page(Screen::Reading, 0);
    }
    pub fn poll_textures(&mut self) {
        let tx = &mut self.textures;
        let Some(job) = tx.job.as_ref() else { return };
        if !job.handle.is_finished() {
            let count = job.progress.load(Ordering::Relaxed);
            if count != tx.count {
                tx.count = count;
                self.touch()
            }
            return;
        }
        let job = tx.job.take().unwrap();
        match job
            .handle
            .join()
            .unwrap_or_else(|_| Err("Texture reader stopped".into()))
        {
            Err(e) => {
                self.texture_page(Screen::Source, 0);
                log::warn!("Texture import: {e}");
                self.notice = if e.starts_with("No compatible") {
                    t::PACK_NO_FILES.into()
                } else if e.contains("different game ID") {
                    t::PACK_BAD_ID.into()
                } else {
                    format!("{}: {e}", t::PACK_ERROR)
                };
            }
            Ok(stage) => {
                let existing = tx.draft.existing(&stage.entry);
                if tx.update && existing.is_some_and(|i| i != tx.index) {
                    self.texture_page(Screen::Source, 0);
                    self.notice = t::PACK_EXISTING.into();
                    return;
                }
                let replace = if tx.update { Some(tx.index) } else { existing };
                tx.update = replace.is_some();
                tx.index = tx.draft.add(stage.entry.clone(), replace);
                tx.stage = Some(stage);
                self.texture_page(Screen::Apply, 0);
            }
        }
    }
    pub fn close_textures(&mut self) {
        self.textures.reset();
    }
    fn texture_back(&mut self, s: Screen) {
        use Screen::*;
        let tx = &mut self.textures;
        match s {
            Library => {
                tx.reset();
                self.page = Page::Mods;
                self.row = self.rows().len() - 1;
            }
            Reading => {
                tx.reset();
                self.texture_page(Library, 0)
            }
            Source if tx.update => {
                tx.update = false;
                self.texture_page(Detail, 4)
            }
            Source | Detail => {
                let i = tx.index.min(tx.original.packs.len().saturating_sub(1));
                tx.reset();
                tx.offset = i / PAGE_SIZE * PAGE_SIZE;
                self.texture_page(Library, i % PAGE_SIZE)
            }
            Categories if tx.stage.is_some() => self.texture_page(Apply, 2),
            Categories => self.texture_page(Detail, 1),
            Remove => self.texture_page(Detail, 5),
            Apply if tx.stage.is_some() => {
                tx.reset();
                self.texture_page(Library, 0)
            }
            Apply => self.texture_page(Detail, 3),
        }
    }
    pub(super) fn texture_action(&mut self, s: Screen, d: Direction) -> bool {
        use Direction::*;
        use Screen::*;
        let row = self.row;
        if d == Back {
            self.texture_back(s);
            return false;
        }
        let tx = &mut self.textures;
        let i = tx.index;
        match s {
            Library if d == Accept => {
                let shown = (tx.draft.packs.len() - tx.offset).min(PAGE_SIZE);
                if row < shown {
                    tx.index = tx.offset + row;
                    self.texture_page(Detail, 0)
                } else if row == shown {
                    tx.update = false;
                    self.texture_page(Source, 0)
                } else {
                    if row == shown + 1 && tx.offset + PAGE_SIZE < tx.draft.packs.len() {
                        tx.offset += PAGE_SIZE;
                    } else {
                        tx.offset = tx.offset.saturating_sub(PAGE_SIZE)
                    }
                    self.row = 0;
                }
            }
            Source if d == Accept => {
                tx.picker = Some(if row == 0 {
                    super::Picker::Textures
                } else {
                    super::Picker::Folder
                })
            }
            Reading if d == Accept => self.texture_back(s),
            Detail => match row {
                0 => {
                    if tx.draft.packs[i].enabled {
                        tx.draft.packs[i].enabled = false
                    } else {
                        tx.draft.activate(i)
                    }
                }
                1 if d == Accept => self.texture_page(Categories, 0),
                2 => tx.draft.packs[i].prewarm ^= true,
                3 if d == Accept && tx.original != tx.draft => self.texture_page(Apply, 0),
                4 if d == Accept => {
                    if tx.original != tx.draft {
                        self.notice = t::PACK_PENDING.into();
                    } else {
                        tx.update = true;
                        self.texture_page(Source, 0)
                    }
                }
                5 if d == Accept => self.texture_page(Remove, 0),
                _ => (),
            },
            Categories => {
                let pack = &mut tx.draft.packs[i];
                if let Some(&category) = pack.counts.keys().nth(row) {
                    if !pack.disabled.remove(&category) {
                        pack.disabled.insert(category);
                    }
                } else if d == Accept {
                    if row == pack.counts.len() {
                        pack.recommended()
                    } else {
                        self.texture_back(s)
                    }
                }
            }
            Apply if d == Accept && row == 2 => self.texture_page(Categories, 0),
            Apply | Remove if d == Accept => {
                if row == 0 {
                    self.texture_back(s);
                    return false;
                }
                if self.busy || self.replaying || self.isolated {
                    return false;
                }
                if s == Remove {
                    tx.draft = tx.original.clone();
                    tx.draft.packs.remove(i);
                }
                if let Err(e) = tx.draft.commit(&self.data, &tx.original, tx.stage.take()) {
                    tx.reset();
                    self.texture_page(Library, 0);
                    self.notice = e.to_string();
                    return false;
                }
                self.restart = Some(Restart::Game);
                self.flush();
                return true;
            }
            _ => (),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Direction::*, Picker, Preferences};
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    fn menu(data: &Path) -> Menu {
        Menu::new(Preferences::default(), data.to_owned())
    }
    fn finish(m: &mut Menu) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while m.page == Page::Textures(Screen::Reading) {
            assert!(Instant::now() < deadline);
            m.poll_textures();
            thread::sleep(Duration::from_millis(1))
        }
        assert_eq!(m.page, Page::Textures(Screen::Apply), "{}", m.notice);
    }

    #[test]
    fn drop_review_categories_restart_and_uninstall() -> crate::Result<()> {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("profile");
        let path = tmp.path().join("SMTIVAHD");
        fs::create_dir_all(path.join("Backgrounds"))?;
        let original = path.join("Backgrounds/tex1_2x2_AB_0.png");
        png::Encoder::new(fs::File::create(&original)?, 1, 1)
            .write_header()?
            .write_image_data(&[50])?;
        let mut m = menu(&data);
        m.replaying = true;
        assert!(!m.accept_texture_drop(path.clone()));
        m.replaying = false;
        m.isolated = true;
        assert!(!m.accept_texture_drop(path.clone()));
        m.isolated = false;
        m.busy = true;
        assert!(!m.accept_texture_drop(path.clone()));
        m.busy = false;
        assert!(m.accept_texture_drop(path.clone()));
        assert!(!m.accept_texture_drop(path.clone()));
        m.action(Back);
        assert_eq!(m.page, Page::Textures(Screen::Library));
        assert_eq!(fs::read_dir(data.join("texture-packs"))?.count(), 0);
        for key in [Accept, Down, Accept] {
            m.action(key);
        }
        assert!(matches!(m.textures.picker.take(), Some(Picker::Folder)));
        m.import_textures(path);
        finish(&mut m);
        assert!(Library::read(&data)?.packs.is_empty());
        m.action(Up);
        m.action(Accept);
        assert_eq!(m.page, Page::Textures(Screen::Categories));
        assert_eq!(m.rows()[0].1, t::OFF);
        m.action(Accept);
        assert_eq!(m.rows()[0].1, t::ON);
        m.action(Back);
        m.action(Up);
        assert!(m.action(Accept));
        assert_eq!(m.restart, Some(Restart::Game));
        assert_eq!(Library::read(&data)?.packs[0].selected(), 1);

        let mut m = menu(&data);
        m.toggle();
        m.row = 8;
        for key in [Accept, Accept, Accept] {
            m.action(key);
        }
        assert_eq!(m.page, Page::Textures(Screen::Detail));
        for key in [Down, Accept, Down, Accept, Back, Down, Down, Accept, Back] {
            m.action(key);
        }
        assert_eq!(m.page, Page::Textures(Screen::Detail));
        assert_eq!(m.textures.draft.packs[0].selected(), 0);
        assert_eq!(Library::read(&data)?.packs[0].selected(), 1);
        for key in [Down, Down, Accept, Down] {
            m.action(key);
        }
        assert_eq!(m.page, Page::Textures(Screen::Remove));
        assert!(m.action(Accept));
        assert!(Library::read(&data)?.packs.is_empty() && original.is_file());
        Ok(())
    }
}
