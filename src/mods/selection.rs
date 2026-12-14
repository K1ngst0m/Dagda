//! Persistent player choices live in the save profile, never beside
//! third-party manifests. A different ordered package list gets a fresh key.
use super::*;
use std::io::Write;
const PAGE: usize = 8;

#[derive(serde::Serialize, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
struct Choices {
    disabled: BTreeSet<String>,
}
#[derive(Clone, Default)]
pub struct Selection {
    file: PathBuf,
    packages: Vec<String>,
    original: Choices,
    staged: Choices,
    offset: usize,
    failure: Option<String>,
}
impl Selection {
    pub(super) fn read(
        data: &Path,
        source: &Path,
        ids: &[String],
        catalog: &install::Catalog,
    ) -> Result<Self> {
        let mut hash = Sha256::new();
        if source.exists() {
            hash.update(source.canonicalize()?.as_os_str().as_encoded_bytes());
        } else {
            hash.update(b"dagda-installed-v1");
        }
        hash.update([0]);
        hash.update(serde_json::to_vec(ids)?);
        let file = data
            .join("mod-profiles")
            .join(format!("{:x}.toml", hash.finalize()));
        let original: Choices = match fs::read_to_string(&file) {
            Ok(text) => toml::from_str(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Choices::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            file,
            packages: ids
                .iter()
                .cloned()
                .chain(catalog.packages.iter().map(|p| p.id.clone()))
                .collect(),
            staged: original.clone(),
            original,
            offset: 0,
            failure: None,
        })
    }
    pub(super) fn recover(data: &Path, source: &Path, error: String) -> Self {
        let mut result = (|| -> Result<Self> {
            let packages = if source.exists() {
                toml::from_str::<Profile>(&fs::read_to_string(source)?)?.packages
            } else {
                vec![]
            };
            let installed = if source == data.join("profile.toml") {
                install::Catalog::read(data)?
            } else {
                Default::default()
            };
            Self::read(data, source, &packages, &installed)
        })()
        .unwrap_or_default();
        result.failure = Some(error);
        result
    }
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
    pub fn editable(&self) -> bool {
        !self.packages.is_empty()
    }
    pub fn changed(&self) -> bool {
        self.original.disabled != self.staged.disabled
    }
    pub fn summary(&self) -> String {
        if self.failure.is_some() {
            return crate::i18n::SKIPPED.into();
        }
        let count = self.packages.len();
        if count == 0 {
            return crate::i18n::NO_PACKAGES.into();
        }
        let enabled = self
            .packages
            .iter()
            .filter(|id| !self.original.disabled.contains(*id))
            .count();
        format!("{enabled} / {count}")
    }
    pub fn reset(&mut self) {
        self.offset = 0;
        self.staged = self.original.clone();
    }
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![(
            crate::i18n::APPLY_AND_RESTART.into(),
            if self.changed() {
                crate::i18n::PENDING.into()
            } else {
                String::new()
            },
        )];
        for id in self.packages.iter().skip(self.offset).take(PAGE) {
            v.push((
                id.clone(),
                if self.staged.disabled.contains(id) {
                    crate::i18n::OFF
                } else {
                    crate::i18n::ON
                }
                .into(),
            ));
        }
        if self.offset + PAGE < self.packages.len() {
            v.push((crate::i18n::NEXT_PAGE.into(), String::new()));
        }
        if self.offset > 0 {
            v.push((crate::i18n::PREVIOUS_PAGE.into(), String::new()));
        }
        v
    }
    pub fn toggle(&mut self, row: usize) -> usize {
        if row == 0 {
            return 0;
        }
        if let Some(id) = self
            .packages
            .get(self.offset + row - 1)
            .filter(|_| row <= PAGE)
        {
            if !self.staged.disabled.remove(id) {
                self.staged.disabled.insert(id.clone());
            }
            return row;
        }
        if row == PAGE + 1 && self.offset + PAGE < self.packages.len() {
            self.offset += PAGE;
        } else {
            self.offset = self.offset.saturating_sub(PAGE);
        }
        1
    }
    pub(super) fn filter(&self, plan: &mut Profile) {
        plan.packages.retain(|p| !self.staged.disabled.contains(p));
    }
    pub fn apply(&self, options: &Options) -> Result<()> {
        // Trial loads must not
        // replace the current game's codec, receipt, hooks or generated files.
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    Active::load_inner(options, Some(self))
                        .map(drop)
                        .map_err(|e| e.to_string())
                })
                .join()
                .map_err(|_| "Mod verification failed")?
        })?;
        let dir = self.file.parent().ok_or("Invalid mod settings path")?;
        fs::create_dir_all(dir)?;
        let mut stage = tempfile::NamedTempFile::new_in(dir)?;
        stage.write_all(toml::to_string(&self.staged)?.as_bytes())?;
        stage.as_file().sync_all()?;
        stage.persist(&self.file)?;
        Ok(())
    }
    pub(super) fn check(&self, current: &Self) -> Result<()> {
        if current.file != self.file
            || current.packages != self.packages
            || current.original.disabled != self.original.disabled
        {
            return Err("Profile changed on disk. Reopen the game first.".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_needs_explicit_consent_to_start_unmodified() -> Result<()> {
        use crate::preferences::{Direction::*, Menu, Page, Restart};
        let dir = tempfile::tempdir()?;
        let profile = dir.path().join("profile.toml");
        let mut m = Menu::new(Default::default(), dir.path().to_owned());
        fs::write(&profile, r#"packages = ["missing", "working"]"#)?;
        m.install_mods(Selection::recover(
            dir.path(),
            &profile,
            "Missing package".into(),
        ));
        assert!(m.open);
        assert_eq!(m.page, Page::ModFailure);
        assert!(!m.action(Accept));
        assert_eq!(m.page, Page::Mods);
        m.action(Down);
        m.action(Accept);
        assert!(m.mods.changed());
        m.toggle();
        assert!(m.open && !m.mods.changed());
        assert_eq!(m.page, Page::ModFailure);
        m.action(Back);
        assert!(m.open);
        m.action(Down);
        m.action(Accept);
        assert!(!m.open);
        assert_eq!(m.mods.summary(), crate::i18n::SKIPPED);
        assert!(!dir.path().join("mod-profiles").exists());
        fs::write(&profile, "packages = [")?;
        m.install_mods(Selection::recover(dir.path(), &profile, "Bad TOML".into()));
        assert!(!m.mods.editable());
        assert!(m.action(Accept));
        assert_eq!(m.restart, Some(Restart::Game));
        Ok(())
    }

    #[test]
    fn pages_do_not_reorder_the_profile() {
        let mut selection = Selection {
            packages: (0..17).map(|n| n.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(selection.toggle(9), 1);
        selection.toggle(8);
        selection.toggle(9);
        selection.toggle(1);
        selection.toggle(2);
        assert_eq!(selection.rows()[8], ("15".into(), crate::i18n::OFF.into()));
        let mut plan = Profile {
            packages: selection.packages.clone(),
            textures: None,
        };
        selection.filter(&mut plan);
        assert_eq!(
            plan.packages,
            (0..15).map(|n| n.to_string()).collect::<Vec<_>>()
        );
        selection.reset();
        assert!(!selection.changed());
        assert_eq!(selection.summary(), "17 / 17");
    }
}
