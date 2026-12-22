//! Save and ExtData share a generation. Backups are published only after
//! both trees are copied and verified. A restore stages on the same volume.
use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::Path,
    time::SystemTime,
};

pub struct Session {
    _lock: File,
}
impl Session {
    pub fn lock(data: &Path) -> Result<Self> {
        fs::create_dir_all(data)?;
        let f = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data.join(".session"))?;
        f.try_lock().map_err(|e| {
            format!(
                "Cannot lock {}. Another game may be using this save folder ({e})",
                data.display()
            )
        })?;
        Ok(Self { _lock: f })
    }
    pub fn acquire(data: &Path) -> Result<Self> {
        let session = Self::lock(data)?;
        let user = data.join("user");
        let old = data.join(".restore-old");
        if old.try_exists()? {
            if !fs::symlink_metadata(&old)?.is_dir() {
                return Err("Invalid recovery directory".into());
            }
            if user.try_exists()? {
                // A crash between commit and cleanup. A backup was already
                // verified, but retain the old generation separately.
                fs::rename(&old, data.join(format!("recovered-{}", now()?)))?;
            } else {
                fs::rename(&old, &user)?;
            }
        }
        Ok(session)
    }
}
fn now() -> Result<u128> {
    Ok(SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos())
}
fn transfer(root: &Path, dst: Option<&Path>, digest: &mut Sha256, depth: usize) -> Result<usize> {
    if depth > 32 || !fs::symlink_metadata(root)?.is_dir() {
        return Err("Invalid save directory".into());
    }
    if let Some(path) = dst {
        fs::create_dir(path)?;
    }
    let mut items = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    items.sort_by_key(|e| e.file_name());
    let mut count = 0;
    for e in items {
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| "Invalid filename in save")?;
        let ty = e.file_type()?;
        digest.update((name.len() as u64).to_le_bytes());
        digest.update(name.as_bytes());
        let out = dst.map(|root| root.join(&name));
        if ty.is_dir() {
            digest.update([1]);
            count += transfer(&e.path(), out.as_deref(), digest, depth + 1)?;
        } else if ty.is_file() {
            digest.update([2]);
            let mut src = File::open(e.path())?;
            digest.update(src.metadata()?.len().to_le_bytes());
            if let Some(out) = out {
                let mut target = File::create_new(&out)?;
                std::io::copy(&mut src, &mut target)?;
                target.sync_all()?;
                src = File::open(out)?;
            }
            let mut sha = Sha256::new();
            std::io::copy(&mut src, &mut sha)?;
            digest.update(sha.finalize());
            count += 1;
        } else {
            return Err(format!("Unsupported save entry {name}").into());
        }
    }
    digest.update([0]);
    Ok(count)
}
pub fn hash(root: &Path, dest: Option<&Path>) -> Result<(String, usize)> {
    let mut h = Sha256::new();
    let n = transfer(root, dest, &mut h, 0)?;
    Ok((format!("{:x}", h.finalize()), n))
}
fn valid(name: &str) -> bool {
    name.split_once('-').is_some_and(|(t, h)| {
        !t.is_empty()
            && t.bytes().all(|c| c.is_ascii_digit())
            && h.len() == 64
            && h.bytes().all(|c| c.is_ascii_hexdigit())
    })
}
pub fn list(data: &Path) -> Result<Vec<String>> {
    let root = data.join("backups");
    if !root.try_exists()? {
        return Ok(vec![]);
    }
    if !fs::symlink_metadata(&root)?.is_dir() {
        return Err("Invalid backup directory".into());
    }
    let mut all = vec![];
    for e in fs::read_dir(root)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type()?.is_dir() && valid(&name) {
            all.push(name);
        }
    }
    all.sort_unstable();
    Ok(all)
}
pub fn backup(data: &Path) -> Result<Option<String>> {
    let user = data.join("user");
    if !user.try_exists()? {
        return Ok(None);
    }
    let (digest, n) = hash(&user, None)?;
    if n == 0 {
        return Ok(None);
    }
    let root = data.join("backups");
    fs::create_dir_all(&root)?;
    if let Some(name) = list(data)?.into_iter().rev().find(|s| s.ends_with(&digest)) {
        if hash(&root.join(&name), None).is_ok_and(|(h, _)| h == digest) {
            return Ok(Some(name));
        }
    }
    let stage = tempfile::tempdir_in(&root)?;
    let copy = stage.path().join("user");
    if hash(&user, Some(&copy))?.0 != digest {
        return Err("Save changed during backup".into());
    }
    let name = format!("{}-{digest}", now()?);
    fs::rename(copy, root.join(&name))?;
    Ok(Some(name))
}
pub fn check(data: &Path, name: &str) -> Result<()> {
    if !valid(name) {
        return Err("Invalid backup ID".into());
    }
    let root = data.join("backups");
    if !fs::symlink_metadata(&root)?.is_dir() {
        return Err("Invalid backup directory".into());
    }
    let (sum, n) = hash(&root.join(name), None)?;
    if n == 0 || !name.ends_with(&sum) {
        return Err("Save backup checksum mismatch".into());
    }
    Ok(())
}

/// Verify and copy while cancellation is still possible. Only commit after
/// the old guest has dropped every handle to its archives.
#[derive(Debug)]
pub struct Prepared {
    stage: tempfile::TempDir,
    id: String,
    files: usize,
}
impl Prepared {
    pub fn stage(data: &Path, name: &str) -> Result<Self> {
        if !valid(name) {
            return Err("Choose a backup ID from --list-backups".into());
        }
        let root = data.join("backups");
        if !fs::symlink_metadata(&root)?.is_dir() {
            return Err("Invalid backup directory".into());
        }
        let source = root.join(name);
        let scratch = tempfile::tempdir_in(data)?;
        let candidate = scratch.path().join("user");
        let (sum, n) = hash(&source, Some(&candidate))?;
        if n == 0 || !name.ends_with(&sum) {
            return Err("Save backup checksum mismatch".into());
        }
        Ok(Self {
            stage: scratch,
            id: name.into(),
            files: n,
        })
    }
    pub fn commit(self, data: &Path) -> Result<()> {
        publish(data, &self.stage.path().join("user"))?;
        println!("restored={} files={}", self.id, self.files);
        Ok(())
    }
}
pub fn restore(data: &Path, name: &str) -> Result<()> {
    Prepared::stage(data, name)?.commit(data)
}

pub fn publish(data: &Path, candidate: &Path) -> Result<()> {
    let user = data.join("user");
    let old = data.join(".restore-old");
    let had = user.try_exists()?;
    if had {
        if let Some(id) = backup(data)? {
            println!("before_restore={id}");
        }
        fs::rename(&user, &old)?;
    }
    if let Err(e) = fs::rename(candidate, &user) {
        if had {
            fs::rename(old, user)?;
        }
        return Err(e.into());
    }
    if had {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_publication_keeps_the_previous_generation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let old = root.join(".restore-old");
        fs::create_dir(&old)?;
        fs::write(old.join("slot"), b"first")?;
        drop(Session::acquire(root)?);
        let user = root.join("user");
        assert_eq!(fs::read(user.join("slot"))?, b"first");
        fs::rename(&user, &old)?;
        fs::create_dir(&user)?;
        fs::write(user.join("slot"), b"next")?;
        drop(Session::acquire(root)?);
        let recovered = fs::read_dir(root)?
            .flatten()
            .find(|f| f.file_name().to_string_lossy().starts_with("recovered-"))
            .unwrap();
        assert_eq!(fs::read(user.join("slot"))?, b"next");
        assert_eq!(fs::read(recovered.path().join("slot"))?, b"first");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed_when_copying_user_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("user"))?;
        let file = root.join("outside");
        fs::write(&file, b"local")?;
        std::os::unix::fs::symlink(&file, root.join("user/link"))?;
        assert!(backup(root).is_err());
        assert!(list(root)?.is_empty());
        Ok(())
    }

    #[test]
    fn transactional_restore_and_corruption() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let _session = Session::acquire(root)?;
        assert!(Session::acquire(root).is_err());
        fs::create_dir_all(root.join("user/extdata"))?;
        fs::create_dir_all(root.join("user/savedata"))?;
        let ext = root.join("user/extdata/sd");
        let save = root.join("user/savedata/main");
        fs::write(&ext, b"ext1")?;
        fs::write(&save, b"v1")?;
        let first = backup(root)?.unwrap();
        assert_eq!(backup(root)?.unwrap(), first);
        fs::write(&save, b"v2")?;
        fs::write(&ext, b"ext2")?;
        restore(root, &first)?;
        assert_eq!(fs::read(&save)?, b"v1");
        assert_eq!(fs::read(&ext)?, b"ext1");
        assert_eq!(list(root)?.len(), 2);
        fs::write(
            root.join("backups").join(&first).join("savedata/main"),
            b"broken",
        )?;
        assert!(restore(root, &first).is_err());
        assert_eq!(fs::read(&save)?, b"v1");
        assert!(restore(root, "../bad").is_err());
        Ok(())
    }
}
