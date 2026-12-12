//! Local scene iteration for headless developer builds only. Checkpoints
//! are disposable and must be paired with the same isolated replay inputs,
//! content, ABI, and on-disk save tree. Never ship them.
use crate::{Options, Result};
use std::{env, fs};
use zakuro_core::System;
#[derive(Default)]
pub struct Scene {
    pub start: u64,
    capture: Vec<u64>,
}
impl Scene {
    pub fn begin(options: &Options, system: &mut System) -> Result<Self> {
        if !options.headless || options.replay.is_none() {
            return Ok(Self::default());
        }
        let mut scene = Self::default();
        if let Ok(list) = env::var("SMT4A_SCENE_SAVE") {
            scene.capture = list
                .split(',')
                .map(str::parse)
                .collect::<std::result::Result<_, _>>()?;
        }
        if let Some(path) = env::var_os("SMT4A_SCENE_LOAD") {
            let bytes = fs::read(path)?;
            let stamp = bytes.get(..8).ok_or("Truncated scene")?;
            scene.start = u64::from_le_bytes(stamp.try_into()?);
            system.load_state(&bytes[8..])?;
            println!("resumed_at={}", scene.start);
        }
        Ok(scene)
    }
    pub fn finish_frame(&self, options: &Options, system: &mut System, frame: u64) -> Result<()> {
        if self.capture.contains(&frame) {
            use std::io::Write;
            let bytes = system.save_state()?;
            let mut f = fs::File::create_new(options.data.join(format!("scene-{frame}.local")))?;
            f.write_all(&frame.to_le_bytes())?;
            f.write_all(&bytes)?;
        }
        Ok(())
    }
}
