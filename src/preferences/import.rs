use super::{Direction, Menu, Page, Restart};
use crate::{
    i18n::*,
    saves::emulator::{self, Import},
};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Sources {
    paths: Vec<PathBuf>,
    selected: usize,
    pending: Option<Import>,
}

impl Menu {
    pub(super) fn open_sources(&mut self) {
        self.page = Page::Sources;
        self.sources = Sources {
            paths: emulator::discover(),
            ..Default::default()
        };
        self.row = 0;
    }

    pub(super) fn source_rows(&self) -> Vec<(String, String)> {
        let s = &self.sources;
        let mut rows = vec![];
        if let Some(path) = s.paths.get(s.selected) {
            let name = path
                .ancestors()
                .nth(4)
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy();
            rows.push((PREVIEW_SAVES.into(), name.into_owned()));
            if s.paths.len() > 1 {
                rows.push((
                    NEXT_SOURCE.into(),
                    format!("{} / {}", s.selected + 1, s.paths.len()),
                ));
            }
        }
        rows.push((CHOOSE_SAVE_FOLDER.into(), String::new()));
        rows
    }

    pub fn source_hint(&self) -> String {
        let s = &self.sources;
        let Some(path) = s.paths.get(s.selected) else {
            return PICK_SDMC.into();
        };
        let base = path.ancestors().nth(4).unwrap_or(path);
        let id = |p: &std::path::Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .take(8)
                .collect::<String>()
        };
        format!(
            "{} / {} / {}",
            base.display(),
            id(path.parent().unwrap_or(path)),
            id(path)
        )
    }

    pub(super) fn source_action(&mut self, d: Direction) {
        let count = self.sources.paths.len();
        if self.row + 1 == self.source_rows().len() {
            self.pick_save = d == Direction::Accept;
        } else if self.row == 0 && d == Direction::Accept {
            self.preview_source();
        } else {
            self.sources.selected =
                (self.sources.selected + if d == Direction::Left { count - 1 } else { 1 }) % count;
        }
    }

    pub fn choose_source(&mut self, folder: PathBuf) {
        match emulator::locate(&folder) {
            Ok(paths) => {
                self.sources = Sources {
                    paths,
                    ..Default::default()
                };
                self.row = 0;
                if self.sources.paths.len() == 1 {
                    self.preview_source();
                }
            }
            Err(e) => {
                log::warn!("Save folder: {e}");
                self.notice = PICK_SDMC.into();
            }
        }
        self.touch();
    }

    fn preview_source(&mut self) {
        match Import::read(&self.sources.paths[self.sources.selected], &self.data) {
            Ok(files) => {
                self.preview = Some(files.preview());
                self.sources.pending = Some(files);
                self.page = Page::Import;
                self.row = 0;
            }
            Err(e) => {
                log::warn!("Save preview: {e}");
                self.notice = BAD_SOURCE.into();
            }
        }
    }

    pub(super) fn confirm_import(&mut self) -> bool {
        let Some(files) = &self.sources.pending else {
            return false;
        };
        if self.busy
            || self.replaying
            || !Import::read(&files.root, &self.data).is_ok_and(|now| &now == files)
        {
            self.notice = SOURCE_CHANGED.into();
            return false;
        }
        self.restart = self
            .sources
            .pending
            .take()
            .map(Box::new)
            .map(Restart::Import);
        self.flush();
        true
    }
}
