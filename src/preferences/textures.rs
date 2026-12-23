//! The live renderer keeps its current pack until a confirmed restart.
//! A cancelled picker, install or removal leaves the library untouched.
use super::{Direction, Menu, Page, Restart};
use crate::{
    i18n as t,
    mods::textures::{self, Library, Live, Staged},
};
include!("../../engine/adapters/pack_menu.rs");

impl Menu {
    fn can_manage_packs(&self) -> bool {
        !(self.isolated || self.busy || self.replaying || self.recovering || self.listening)
    }
    fn ensure_pack_menu(&mut self) {
        if !self.open {
            self.toggle()
        }
    }
    fn pack_row(&self) -> usize {
        self.rows().len() - 1
    }
    fn finish_packs(&mut self, batch: mido::mods::transaction::Batch) -> crate::Result<()> {
        self.finish_mods(batch)?;
        self.restart = Some(Restart::Game);
        Ok(())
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
        let reader = std::sync::Arc::downgrade(&m.textures.job.as_ref().unwrap().progress);
        m.action(Back);
        assert_eq!(m.page, Page::Textures(Screen::Library));
        assert!(Library::read(&data)?.packs.is_empty());
        // Returning to the library no longer waits on I/O. A job cancelled
        // before its first read need not have created a directory at all.
        let root = data.join("texture-packs");
        let deadline = Instant::now() + Duration::from_secs(5);
        while reader.strong_count() > 0 || (root.exists() && fs::read_dir(&root)?.next().is_some())
        {
            assert!(
                Instant::now() < deadline,
                "cancelled import left staging files"
            );
            thread::sleep(Duration::from_millis(1));
        }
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
