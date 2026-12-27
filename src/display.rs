//! USA v2 texture identities. Like the entry list these are identifiers only.
//! CityHash64 of raw base levels from tex/stex (portraits, DevilGtix,
//! backgrounds, windows and HUD), the shared jakyou_all_mido atlases,
//! and player BCH colour maps including both outfit lighting variants.
use std::collections::HashMap;
use zakuro_fs::Title;

/// The first field uses this program from the USA v2 default shader
/// container. The base RomFS only supplies a prediction. Mido verifies the
/// program and operands uploaded by the running game, including mods.
pub fn mesh(title: &Title) -> Option<(zakuro_gpu::shader::ShaderUnit, [u32; 24])> {
    const FILE: &str = "ddefshader.bch";
    let file = title.romfs.as_ref()?.lookup(FILE).ok()?;
    if file.data_size != 82_688 {
        return None;
    }
    let bytes = title.read_romfs(&file, 0, 3600)?;
    let mut unit = zakuro_gpu::shader::ShaderUnit::new();
    // 473 instruction words followed by operand and mask pairs.
    for word in bytes[1068..2960].chunks_exact(4) {
        unit.upload_program(u32::from_le_bytes(word.try_into().ok()?));
    }
    for pair in bytes[2960..3600].chunks_exact(8) {
        unit.upload_descriptor(u32::from_le_bytes(pair[..4].try_into().ok()?));
    }
    if unit.fingerprint() != 0x956a_fb65_0394_cdc3 {
        return None;
    }
    const UNUSED: u32 = u32::MAX;
    let outputs = [
        0, 1, 2, 3, 12, 13, 14, 15, 16, 17, 20, 21, 24, 25, 4, 5, 6, 7, 8, 9, 10, 18, UNUSED,
        UNUSED,
    ];
    Some((unit, outputs))
}

pub fn layers(title: &Title) -> HashMap<u64, u8> {
    let mut keys = mido::art::layer_profile(include_str!("../profiles/usa-v2.layers"));
    // Decoded model colour maps, verified on the lit player batches.
    for id in [
        0x9D957315EEC30C38,
        0x4A023D12D5AA9347,
        0x66ABBB8838CD8F0A,
        0x972652D41C546A3E,
        0x6385F4969DC60787,
        0xB9EA2F6B80173EF8,
        0xDB2F67D14BF1C3B4,
    ] {
        keys.insert(id, 2);
    }
    mido::art::font_layers(title, &mut keys);
    keys
}
/// Compose at window resolution before reading back the game and HUD.
/// Native HD needs neither material tags nor the filter's source grid.
pub fn render<'a>(
    system: &'a mut zakuro_core::System,
    ui: &crate::ui::Ui,
    size: (u32, u32),
    aspect: f32,
    style: u32,
    mask: u32,
    gain: u8,
    sharpness: u8,
    target: Option<zakuro_gpu::PresentImage<'_>>,
) -> crate::Result<Option<&'a [u8]>> {
    let (canvas, layout, _) = ui.output(size, aspect);
    let (opacity, dy) = ui.presentation();
    let (cw, ch) = (canvas.width(), canvas.height());
    let damage = ui.damage();
    let params = zakuro_gpu::DisplayParams {
        damage: damage.as_deref(),
        target,
        size: [size.0, size.1],
        canvas: if ui.active { [cw, ch] } else { [0, 0] },
        revision: ui.generation,
        pixels: if ui.active { canvas.data() } else { &[] },
        offset: [layout.left, layout.top + dy * layout.scale],
        gap: layout.gap,
        column_gap: layout.column_gap(cw),
        opacity,
        style,
        mask,
        gain: gain as f32 / 10.,
        sharpness: sharpness as f32 / 100.,
    };
    Ok(system.display_top(&params)?)
}

// Headless verification renders the same guest tick and UI at each setting.
// No additional ticks, command-list replays, or writes to guest memory.
pub fn compare(
    system: &mut zakuro_core::System,
    ui: &mut crate::ui::Ui,
    observer: &crate::game::Game,
    aspect: f32,
    frame: u64,
    dir: &std::path::Path,
    original: (u32, u32),
) -> crate::Result<()> {
    for height in [1080, 2160] {
        let size = ((height as f32 * aspect).round() as u32, height);
        ui.resize(size, aspect);
        ui.compose(observer, None, None);
        if let Some((pixels, w, h)) =
            system.upright_screen(zakuro_common::Screen::Top, system.shows_between())
        {
            let direct = ui.capture(&pixels, w, h, aspect, height, false);
            crate::save_ppm(
                &dir.join(format!("{frame}-{height}-direct.ppm")),
                direct.data(),
                direct.width(),
                direct.height(),
            )?;
        }
        for (name, style, mask) in [
            ("native", 0, 0),
            ("sharpen-scene", 0, 1),
            ("brighten-scene", 0, 1),
            ("lcd", 1, 3),
            ("crt", 2, 3),
            ("scene", 2, 1),
            ("actor", 2, 2),
            ("ui", 2, 4),
            ("all", 2, 7),
        ] {
            let between = system.shows_between();
            let started = std::time::Instant::now();
            let output = render(
                system,
                ui,
                size,
                aspect,
                style,
                mask,
                if name == "brighten-scene" {
                    12
                } else if style == 0 {
                    10
                } else {
                    11
                },
                if name == "sharpen-scene" { 80 } else { 0 },
                None,
            )?
            .ok_or("No layered screen for comparison")?;
            println!(
                "display frame={frame} height={height} mode={name} overlay={}x{} between={} us={}",
                ui.canvas.width(),
                ui.canvas.height(),
                between,
                started.elapsed().as_micros()
            );
            crate::save_ppm(
                &dir.join(format!("{frame}-{height}-{name}.ppm")),
                output,
                size.0,
                size.1,
            )?;
        }
    }
    ui.resize(original, aspect);
    ui.compose(observer, None, None);
    Ok(())
}
