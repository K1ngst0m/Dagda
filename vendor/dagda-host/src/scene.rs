//! Local scene iteration for headless developer builds only. Checkpoints
//! are disposable and must be paired with the same isolated replay inputs,
//! content, ABI, and on-disk save tree. Never ship them.
use crate::Result;
use std::fs;
use std::path::{Component, Path, PathBuf};
use zakuro_core::{
    services::{
        fs::{FileBacking, FsState},
        host_archive::HostArchive,
    },
    System,
};
#[derive(Default)]
pub struct Scene {
    pub start: u64,
    capture: Vec<u64>,
}
impl Scene {
    pub fn begin(
        replaying_headless: bool,
        env: impl Fn(&str) -> Option<std::ffi::OsString>,
        system: &mut System,
    ) -> Result<Self> {
        if !replaying_headless {
            return Ok(Self::default());
        }
        let mut scene = Self::default();
        if let Some(list) = env("SCENE_SAVE").and_then(|v| v.into_string().ok()) {
            scene.capture = list
                .split(',')
                .map(str::parse)
                .collect::<std::result::Result<_, _>>()?;
        }
        if let Some(path) = env("SCENE_LOAD") {
            let bytes = fs::read(path)?;
            let stamp = bytes.get(..8).ok_or("Truncated scene")?;
            scene.start = u64::from_le_bytes(stamp.try_into()?);
            system.load_state(&bytes[8..])?;
            localize(&mut system.services.fs)?;
            println!("resumed_at={}", scene.start);
        }
        Ok(scene)
    }
    pub fn finish_frame(&self, data: &Path, system: &mut System, frame: u64) -> Result<()> {
        if self.capture.contains(&frame) {
            use std::io::Write;
            let bytes = system.save_state()?;
            let mut f = fs::File::create_new(data.join(format!("scene-{frame}.local")))?;
            f.write_all(&frame.to_le_bytes())?;
            f.write_all(&bytes)?;
        }
        Ok(())
    }
}

// A checkpoint can be resumed in a new replay directory. The runtime
// retains this run's user_dir but serializes open archives and file
// handles with their old paths. Redirect both before the first tick.
fn remap(path: &Path, user: &Path) -> Result<PathBuf> {
    let suffix = path
        .ancestors()
        .find_map(|p| {
            if p.file_name()? != "user" {
                return None;
            }
            let suffix = path.strip_prefix(p).ok()?;
            let Component::Normal(root) = suffix.components().next()? else {
                return None;
            };
            matches!(root.to_str()?, "savedata" | "extdata" | "sdmc" | "nand").then_some(suffix)
        })
        .ok_or("Unknown writable path in replay checkpoint")?;
    if !suffix
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Invalid path in replay checkpoint".into());
    }
    Ok(user.join(suffix))
}

fn localize(fs: &mut FsState) -> Result<()> {
    for archive in fs.archives.values_mut().filter_map(|a| a.host.as_mut()) {
        let root = archive.resolve("").map_err(|_| "Missing archive root")?;
        *archive = HostArchive::at(remap(&root, &fs.user_dir)?);
    }
    for file in fs.files.values_mut() {
        if let FileBacking::Host(path) = &mut file.backing {
            *path = remap(path, &fs.user_dir)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::services::fs::{OpenArchive, OpenFile};

    #[test]
    fn restored_writable_handles_follow_the_replay_directory() -> Result<()> {
        let mut fs = FsState::default();
        fs.user_dir = PathBuf::from("new/user");
        let old = Path::new("old/data/user");
        fs.archives.insert(
            1,
            OpenArchive {
                id: 4,
                ncch_path: None,
                host: Some(HostArchive::save_data(old, 17)),
            },
        );
        fs.files.insert(
            2,
            OpenFile {
                path: "a".into(),
                backing: FileBacking::Host(old.join("extdata/slot/a")),
            },
        );
        localize(&mut fs)?;
        assert_eq!(
            fs.archives[&1].host,
            Some(HostArchive::save_data(&fs.user_dir, 17))
        );
        assert!(
            matches!(&fs.files[&2].backing,FileBacking::Host(p) if *p==fs.user_dir.join("extdata/slot/a"))
        );
        assert!(remap(Path::new("other/data"), &fs.user_dir).is_err());
        assert!(remap(Path::new("user/savedata/../../outside"), &fs.user_dir).is_err());
        Ok(())
    }
}
