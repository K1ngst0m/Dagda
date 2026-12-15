//! USA v2 texture identities. Like the entry list these are identifiers only.
//! CityHash64 of raw base levels from tex/stex (portraits, DevilGtix,
//! backgrounds, windows and HUD), the shared jakyou_all_mido atlases,
//! and player BCH colour maps including both outfit lighting variants.
use std::collections::HashMap;
use zakuro_fs::Title;
use zakuro_gpu::pack::texture_id;

fn glyph_pages(bytes: &[u8], keys: &mut HashMap<u64, u8>) -> Option<()> {
    let word = |at: usize| {
        Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
    };
    let sheet = word(36)?;
    let size = word(sheet + 4)?;
    let pages = word(sheet + 8)? & 65535;
    let start = word(sheet + 20)?;
    if size == 0 || pages == 0 {
        return None;
    }
    let end = start.checked_add(size.checked_mul(pages)?)?;
    for page in bytes.get(start..end)?.chunks_exact(size) {
        keys.insert(texture_id(page), 4);
    }
    Some(())
}

pub fn layers(title: &Title) -> HashMap<u64, u8> {
    let mut keys: HashMap<u64, u8> = include_str!("../profiles/usa-v2.layers")
        .lines()
        .map(|line| {
            let (id, layer) = line.split_once(' ').expect("texture profile");
            (u64::from_str_radix(id, 16).unwrap(), layer.parse().unwrap())
        })
        .collect();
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
    for name in [
        "TsukuMin_9_9",
        "TsukuMin_12_12",
        "TsukuMin_14_14",
        "TsukuMin_16_16",
        "demo_font",
    ] {
        if let Some(font) = crate::ui::assets::read(title, &format!("font/{name}.bcfnt")) {
            glyph_pages(&font, &mut keys);
        }
    }
    keys
}
#[test]
fn all_font_sheets_are_ui() {
    let mut bytes = [0u8; 80];
    bytes[36] = 40;
    bytes[44] = 8;
    bytes[48] = 2;
    bytes[60] = 64;
    bytes[79] = 3;
    let mut keys = HashMap::new();
    glyph_pages(&bytes, &mut keys).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[&texture_id(&bytes[72..])], 4);
    assert!(glyph_pages(&bytes[..79], &mut keys).is_none());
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
    let layout = ui.fit.layout(size, aspect, ui.edges);
    let (opacity, dy) = ui.presentation();
    let (cw, ch) = (ui.canvas.width(), ui.canvas.height());
    let damage = ui.damage();
    let params = zakuro_gpu::DisplayParams {
        damage: damage.as_deref(),
        target,
        size: [size.0, size.1],
        canvas: if ui.active { [cw, ch] } else { [0, 0] },
        revision: ui.generation,
        pixels: if ui.active { ui.canvas.data() } else { &[] },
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
