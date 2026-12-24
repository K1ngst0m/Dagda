use crate::Result;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
use zakuro_core::{loader, mods, recompiled::Library, Config, System};

pub struct Revision {
    pub id: u64,
    pub code: &'static str,
    pub product: &'static str,
}
pub const JP: Revision = Revision {
    id: 0x0004_0000_0016_6B00,
    product: "CTR-P-BG4J",
    code: "e2368c13f2a5da5a7223d264f5f586d2e9ab922e4b4ff97a3e9723e1acf3c5d0",
};
pub const BASE: Revision = Revision {
    id: 0x0004_0000_0019_A200,
    product: "CTR-P-BG4E",
    code: "0b5338c4eace771ae809a06977a785ea4e00fd41c63e58d3f05fa6a255561bbe",
};
pub const TITLE: u64 = BASE.id;
pub const CODE_SHA: &str = BASE.code;
const _: () = assert!(recomp_abi::ABI == 8);
const ENTRIES: &str = include_str!("../profiles/usa-v2.entries");

fn entries() -> Vec<u32> {
    ENTRIES
        .lines()
        .map(|s| u32::from_str_radix(s, 16).expect("profile format"))
        .collect()
}

/// Validate the base game separately from the applied content. The only game data
/// the executable contains is a list of additional function start addresses.
pub fn verify(path: &Path) -> Result<()> {
    let title = zakuro_fs::Title::load(path)?;
    if title.program_id() == JP.id {
        return Err("Use the Japanese game with --jp-donor and the USA v2 game with --game".into());
    }
    if title.program_id() != TITLE {
        return Err(format!(
            "Expected the USA v2 game ({TITLE:016X}), got {:016X}",
            title.program_id()
        )
        .into());
    }
    if title.ncch.product_code != BASE.product || title.romfs.is_none() {
        return Err(crate::i18n::BASE_DAMAGED.into());
    }
    let hash = format!("{:x}", Sha256::digest(title.code()?));
    if hash != CODE_SHA {
        return Err(format!(
            "Unknown .code SHA-256 {hash}. This build supports the unmodified USA v2 base game."
        )
        .into());
    }
    Ok(())
}

pub fn boot(
    options: &crate::Options,
    clock: Option<u64>,
    active: &mut crate::mods::Active,
    shared: Option<std::sync::Arc<zakuro_gpu::SharedDevice>>,
    renderer: mido::presenter::Renderer,
) -> Result<System> {
    let (path, data) = (&options.game, &options.data);
    let hardware = renderer != mido::presenter::Renderer::Software;
    let device = shared.or_else(|| {
        (hardware && options.interpolate)
            .then(|| {
                zakuro_gpu::SharedDevice::new()
                    .map(std::sync::Arc::new)
                    .map_err(|e| log::warn!("Vulkan: {e}"))
                    .ok()
            })
            .flatten()
    });
    let managed = if options.safe_mode || options.console || active.selection.failure().is_some() {
        None
    } else {
        crate::mods::textures::Library::read(data)
            .unwrap_or_else(|e| {
                log::warn!("Texture packs: {e}");
                Default::default()
            })
            .packs
            .into_iter()
            .find(|p| p.enabled)
    };
    let mod_root = active.root();
    let mut system = loader::load(
        path,
        Config {
            data_dir: Some(data.to_owned()),
            dlc: options.dlc.iter().map(|p| p.path.clone()).collect(),
            donor: active.donor.clone(),
            mod_data_dir: mod_root.clone(),
            clock,
            resolution: if hardware { options.resolution } else { 1 },
            device,
            interpolate: hardware && options.interpolate,
            hardware_renderer: hardware,
            texture_packs: !options.safe_mode
                && !options.console
                && managed.is_none()
                && active.textures.is_none(),
            find_recompiled: false,
            ..Default::default()
        },
    )?;
    if let Some(p) = &options.dlc {
        if !system.dlc.iter().any(|d| p.matches(d)) {
            return Err(
                "Could not mount the selected USA DLC. Check the file and try again.".into(),
            );
        }
    }
    if !options.console && hardware {
        // Queue masked pipelines alongside code generation, including the
        // first F1 switch from an unfiltered desktop session.
        if !options.headless || options.prefs.filtered() {
            system.gpu.prewarm_display_layers();
        }
        system.gpu.enable_anisotropy();
        if options.prefs.text_locale == "en" && (managed.is_some() || active.textures.is_some()) {
            system
                .gpu
                .set_dialogue_sheets(crate::mods::textures::dialogue::SHEETS);
        }
        if let Some(entry) = managed {
            active.live_textures.mount(data, &mut system.gpu, &entry);
        } else if let Some(rules) = &active.textures {
            let dir = mods::textures(data, TITLE);
            let mut pack = zakuro_gpu::pack::Pack::open_with(&dir, rules);
            if let Some(pack) = pack.as_mut() {
                crate::mods::textures::dialogue::complete(pack);
            }
            if let Some(pack) = pack.as_mut().filter(|_| rules.prewarm) {
                crate::mods::textures::anticipate(data, pack, system.gpu.scale());
            }
            system.gpu.set_texture_pack(pack.map(std::sync::Arc::new));
        }
    }
    system.memory.text_codec = active.codec.encoding();
    if !options.console {
        system.config.texture_read = Some(crate::mods::textures::preview);
        if options.aspect != crate::projection::BASE {
            system.gpu.sprite_transform =
                Some((crate::projection::BASE / options.aspect, mido::sprites::fit));
        }
        system.gpu.draw_uniforms = Some(crate::projection::mido);
        system.gpu.immediate_transform = Some((
            crate::projection::BASE / options.aspect,
            crate::projection::overlay,
        ));
    }
    let title = system.title.as_ref().ok_or("Loader returned no title")?;
    let (code, patched) = mods::code(title, Some(mod_root.as_ref().unwrap_or(data)))?;
    let loose = mods::dir(data, TITLE);
    active.modified |= (patched && mod_root.is_none())
        || (mod_root.is_none()
            && (loose.join("romfs").exists() || loose.join("romfs_append").exists()));
    let start = Instant::now();
    let hints = if patched { Vec::new() } else { entries() };
    let mut hooks = if options.aspect != crate::projection::BASE {
        crate::projection::HOOKS
    } else {
        &[]
    }
    .to_vec();
    if !options.console {
        hooks.push((crate::mapper::PC, crate::mapper::hook));
        hooks.extend_from_slice(crate::camera::HOOKS);
    }
    crate::mods::logic::install(std::mem::take(&mut active.logic), &mut hooks);
    let hook_pcs = hooks.iter().map(|h| h.0).collect::<Vec<_>>();
    println!(
        "render scale={} aspect={:.4} interpolation={}",
        system.gpu.scale(),
        options.aspect,
        system.gpu.interpolates()
    );
    let image = zakuro_aot::compile_title(
        TITLE,
        &title.exheader,
        &code,
        &hook_pcs,
        &hints,
        zakuro_aot::CompileOptions {
            observe: crate::game::PROBES,
            ..Default::default()
        },
        |_, _| {},
    );
    let count = image.entries.len();
    if count == 0 || !image.entries.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err("AOT compiler returned invalid entries".into());
    }
    let mut library = Library::direct(
        image
            .into_loaded_exec()?
            .with_overrides(&hooks)
            .with_plugin_state(crate::projection::state(options.aspect)),
    );
    let stale = library.check(&mut system.memory);
    if stale != 0 {
        return Err(
            format!("Executable changed since compilation ({stale} stale functions)").into(),
        );
    }
    println!("program={TITLE:016X} backend=direct abi={} hints={} entries={count} patched={patched} codegen_ms={}",recomp_abi::ABI,hints.len(),start.elapsed().as_millis());
    system.recompiled = Some(library);
    Ok(system)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_is_for_us_v2() {
        assert_eq!(
            format!("{:x}", Sha256::digest(ENTRIES.as_bytes())),
            "0ade2ccb29ae08a45dd70996115b3c4796a232c854014d0234a1962b8ee3a252"
        );
        let mut starts = entries();
        assert_eq!(starts.len(), 181);
        assert!(starts.iter().all(|&pc| (0x100000..0x526000).contains(&pc)));
        starts.sort_unstable();
        starts.dedup();
        assert_eq!(starts.len(), 181);
    }
}
