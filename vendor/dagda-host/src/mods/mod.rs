//! Common mod formats. Installation and loading use the same manifest and validators.
pub mod archive;
pub mod charset;
pub mod code;
pub mod language;
pub mod message;
pub mod model;

use crate::Result;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use zakuro_fs::Title;
fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn half(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default)]
    pub packages: Vec<String>,
    pub textures: Option<zakuro_gpu::pack::Rules>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub api: u16,
    pub id: String,
    pub version: String,
    pub code_sha256: String,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub overrides: Vec<String>,
    #[serde(default)]
    pub ui: BTreeMap<String, String>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub models: BTreeMap<String, String>,
    #[serde(default)]
    pub archive: BTreeMap<String, String>,
    #[serde(default)]
    pub messages: Vec<Message>,
    pub code_patch: Option<String>,
    pub battle_reward: Option<String>,
    pub battle_experience: Option<String>,
    pub skill_cost: Option<String>,
    pub font: Option<charset::Typeface>,
    pub language: Option<language::Language>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub file: String,
    pub id: u32,
    pub from: String,
    pub to: String,
}

pub fn safe_path(p: &str) -> Result<()> {
    if p.is_empty()
        || p.len() > 240
        || p.contains(['\\', ':', '\0'])
        || p.split('/')
            .any(|s| s.is_empty() || s == "." || s == ".." || s.ends_with([' ', '.']))
    {
        return Err(format!("Invalid relative path {p:?}").into());
    }
    Ok(())
}
pub fn original<'a>(t: &'a Title, p: &str) -> Result<&'a [u8]> {
    safe_path(p)?;
    let file = t.romfs.as_ref().ok_or("No RomFS")?.lookup(p)?;
    t.read_romfs(&file, 0, file.data_size as usize)
        .ok_or_else(|| format!("Missing RomFS file: {p}").into())
}
pub fn local(root: &Path, path: &str) -> Result<Vec<u8>> {
    safe_path(path)?;
    let file = root.join(path).canonicalize()?;
    if !file.starts_with(root) || !file.is_file() {
        return Err(format!("Invalid package file {path:?}").into());
    }
    Ok(fs::read(file)?)
}
pub fn claim(owners: &mut BTreeMap<String, String>, key: String, m: &Manifest) -> Result<()> {
    if let Some(prev) = owners.insert(key.clone(), m.id.clone()) {
        if prev.starts_with('@')
            || !m.overrides.contains(&prev)
            || matches!(
                key.as_str(),
                "battle_reward" | "battle_experience" | "skill_cost"
            )
            || prev == m.id
        {
            return Err(format!("Conflicting edits to {key} by {prev} and {}", m.id).into());
        }
    }
    Ok(())
}
