//! Change the game's perspective at camera setup and at direct matrix construction.
use zakuro_aot::{AotExecContext, OverrideFn, PluginState};
pub const BASE: f32 = 400. / 240.;
pub const TALL: f32 = 16. / 10.;
pub const WIDE: f32 = 16. / 9.;
pub const ULTRA: f32 = 21. / 9.;
pub const HOOKS: &[(u32, OverrideFn)] = &[(0x1523b8, camera), (0x16fba0, perspective)];

pub fn state(aspect: f32) -> PluginState {
    PluginState([aspect.to_bits() as u64, 0, 0, 0])
}

fn matches_top(aspect: f32) -> bool {
    (aspect - BASE).abs() < 0.001
}

/// The AOT entry expects the original PC, ARM state, and one live guest call.
/// Do not retain a Rust borrow while the original can call another override.
unsafe fn run(ec: *mut AotExecContext, body: *const u8, index: usize, s: usize) {
    let context = &mut *ec;
    let cpu = &mut context.ctx;
    cpu.r[15] = HOOKS[index].0;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let aspect = f32::from_bits(context.plugin_state.0[0] as u32);
    if aspect != BASE && matches_top(f32::from_bits(*cpu.vfp.add(s))) {
        *cpu.vfp.add(s) = aspect.to_bits();
        context.plugin_state.0[1 + index] = context.plugin_state.0[1 + index].wrapping_add(1);
    }
    let call: OverrideFn = std::mem::transmute(context.aot_enter_ptr);
    cpu.depth += 1;
    call(ec, body);
    (*ec).ctx.depth -= 1;
}
macro_rules! export {
    ($name:ident,$i:expr,$s:expr) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $i, $s)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $i, $s)
        }
    };
}
export!(camera, 0, 3);
export!(perspective, 1, 1);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn change_top_only_once() {
        assert!(matches_top(5. / 3.));
        for x in [4. / 3., TALL, WIDE, ULTRA, f32::NAN] {
            assert!(!matches_top(x))
        }
    }
}

// Field action signs are perspective billboards, not part of the 2D map.
// Immediate draws run on the emulation thread. Pass only the overlap to
// the host; the renderer still receives the original four vertices.
std::thread_local! {
    static BATTLE_INFO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TARGETING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RELIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FIELD_BANNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MAPPER: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static WORLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // The dark strip precedes its individual glyph draws. Carry the
    // measured run width across vblanks, resetting on exit from the map.
    static SIGN_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(126.) };
    static GLYPH_END: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    static TOKYO_SIGN: std::cell::Cell<Option<(f32,f32)>> = const { std::cell::Cell::new(None) };
    static RESULT_SLIDE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    static TURN_SHEET: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static FACE_SLOTS: std::cell::Cell<[Option<[u8;2]>;4]> = const { std::cell::Cell::new([None;4]) };
    static PARTY_MARKS: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static PLAY_LOG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CAMP_VIEW: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static BOOK_SELECTION: std::cell::Cell<Option<[f32;4]>> = const { std::cell::Cell::new(None) };
    static MATERIALS: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static DETAIL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SWAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INTERFACE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
    static BOOK_SPLIT: std::cell::Cell<Option<BookPose>> = const { std::cell::Cell::new(None) };
    static BOOK_BUST: std::cell::Cell<Option<[f32;4]>> = const { std::cell::Cell::new(None) };
    static QUEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PARTNER_TEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PARTNER_DETAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static PARTNERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INHERITANCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BOOK: std::cell::Cell<BookPage> = const { std::cell::Cell::new(BookPage::Closed) };
    static CATHEDRAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static NOTICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHIFT: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    static SIGN_OVER_MAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn result_cards(slide: Option<f32>) {
    RESULT_SLIDE.set(slide);
}

// Keep each complete 3DS card as one piece. The level stamp, digits and
// portrait all share the same local coordinates, including during the slide.
const RESULT_SCALE: f32 = 2.40;
fn result_origin(slot: f32, slide: f32) -> (f32, f32) {
    (37. + slot * 204. + slide * 3., 144.)
}
fn result_point(p: &mut [f32; 4], inverse: f32, x: f32, y: f32) {
    let fit = inverse.min(BASE / WIDE) / 3.;
    p[0] = 200. + (x - 640.) * fit;
    p[1] = 120. + (y - 360.) * fit / inverse;
}
fn result_quad(
    inverse: f32,
    slide: f32,
    vertices: &mut [[[f32; 4]; 16]],
    bounds: [f32; 4],
) -> bool {
    let [l, t, r, b] = bounds;
    if t < 39. || b > 151. || r - l > 110. {
        return false;
    }
    let slot = ((l + r - 2. * slide - 115.) / 190.).round().clamp(0., 3.);
    let (x, y) = result_origin(slot, slide);
    for v in vertices {
        let p = &mut v[0];
        let dx = (p[0] - 19. - slot * 95. - slide) * RESULT_SCALE;
        let dy = (p[1] - 40.) * RESULT_SCALE;
        result_point(p, inverse, x + dx, y + dy);
    }
    true
}
// The notice uses a full-screen black wash followed by its frame, text
// and advance mark. The guest removes the wash completely between lines.
// Scope the transform to one submission so the following caption keeps
// its normal size even if the dialogue controller has not changed yet.
pub fn cathedral_dialogue(active: bool) {
    CATHEDRAL.set(active);
    NOTICE.set(false);
}
pub fn camp_view(rows: u32, log: bool) {
    PLAY_LOG.set(log);
    CAMP_VIEW.set(rows);
}
pub fn fusion_materials(active: bool) {
    MATERIALS.set(active);
}
pub fn swap_sheet(active: bool) {
    SWAP.set(active);
    if !active {
        MATERIALS.set(false);
        DETAIL.set(false);
        INHERITANCE.set(false);
    }
}

// Some busts extend to the last texel. A freestanding crop would leave a
// straight cut across the body when the grid below the portrait disappears.
pub fn book_selection(bounds: Option<[f32; 4]>) {
    BOOK_SELECTION.set(bounds);
}

// Detail tabs replace the selector with a wider skill or biography list.
pub fn party_detail(detail: bool) {
    DETAIL.set(detail);
}

// Guest speech icons follow the visible grid (including sort order), not
// saved demon IDs. No new drawing is different from a grid without marks.
pub fn take_party_marks() -> Option<u32> {
    PARTY_MARKS.take()
}

fn party_mark(vertices: &[[zakuro_gpu::shader::Vec4; 16]]) {
    let [x, y, z, _] = vertices[0][0];
    let [r, b, _, _] = vertices[3][0];
    if z == 105. / 256. && x == 0. && y == 1. && r == 8. {
        PARTY_MARKS.set(Some(PARTY_MARKS.get().unwrap_or_default()));
    }
    if z != 55. / 256.
        || r - x != 24.
        || b - y != 16.
        || vertices[0][2][..2] != [0.5, 0.375]
        || vertices[3][2][..2] != [0.59375, 0.5]
    {
        return;
    }
    let (left, step, row) = match y as i32 {
        32 => (-1., 79., 0),
        85 => (-1., 79., 1),
        126 => (-1., 79., 2),
        1 => (2., 79., 0),
        y @ 25..=125 if (y - 25) % 20 == 0 => (15., 76., 1 + (y - 25) / 20),
        _ => return,
    };
    if let Some(col) = (0..4).find(|&col| x == left + col as f32 * step) {
        PARTY_MARKS.set(Some(
            PARTY_MARKS.get().unwrap_or_default() | 1 << (row * 4 + col),
        ));
    }
}

pub fn interface_size(percent: u8) {
    INTERFACE.set(f32::from(percent) / 100.);
}

pub fn journal(active: bool) {
    QUEST.set(active);
}
pub fn partner_text(redraw: bool) {
    PARTNER_TEXT.set(redraw);
}
pub fn partners(active: bool, details: bool) {
    PARTNERS.set(active);
    PARTNER_DETAILS.set(details);
}
pub fn inheritance(active: bool) {
    INHERITANCE.set(active);
}
#[derive(Clone, Copy)]
pub struct BookPose {
    pub bounds: [f32; 4],
    pub framed: bool,
}
pub fn book_split_bust(pose: Option<BookPose>) {
    BOOK_SPLIT.set(pose);
}
#[derive(Clone, Copy, PartialEq)]
enum BookPage {
    Closed,
    Data,
    List,
    Quote,
    Leaving,
}
pub fn compendium(view: crate::game::View) {
    let page = if view.demon_data {
        BookPage::Data
    } else if !view.compendium() {
        BookPage::Closed
    } else if view.confirming || view.choice.is_some() {
        BookPage::Quote
    } else if view.ready {
        BookPage::List
    } else {
        BookPage::Leaving
    };
    let old = BOOK.replace(page);
    if old != page && (page == BookPage::Closed || old == BookPage::Closed) {
        BOOK_BUST.set(None);
        BOOK_SELECTION.set(None);
        BOOK_SPLIT.set(None);
    }
}
pub fn take_battle_info() -> bool {
    BATTLE_INFO.replace(false)
}
// The prompt slides off by four guest pixels every two display ticks.
// Six steps take the last glyph below the 240-pixel game image.
const MAPPER_SLIDE: u8 = 12;
pub fn mapper(view: crate::game::View) {
    MAPPER.set(
        if view.page != crate::game::Page::Field || view.choice.is_some() {
            0
        } else if view.mode == 1 {
            MAPPER_SLIDE
        } else {
            MAPPER.get().saturating_sub(1)
        },
    );
}
pub fn targeting(active: bool) {
    TARGETING.set(active);
}
pub fn take_field_sign() -> bool {
    SIGN_OVER_MAP.replace(false)
}

pub fn sync_hud(world: bool, shift: f32) -> (bool, bool) {
    TURN_SHEET.set(None);
    let end = GLYPH_END.replace(0.);
    if !world {
        SIGN_WIDTH.set(126.);
    } else if end > 69. {
        SIGN_WIDTH.set(end - 69.);
    }
    TOKYO_SIGN.set(None);
    WORLD.set(world);
    SHIFT.set(shift);
    (RELIC.replace(false), FIELD_BANNER.replace(false))
}

// The voxel head and glasses share the 128x64 material. The blue chamber
// uses separate meshes, so moving the camera would move the room as well.
pub fn mido(regs: &[u32], vs: &zakuro_gpu::shader::ShaderUnit) -> Option<[(usize, [f32; 4]); 2]> {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_VERTEX_COUNT};
    let weight = SHIFT.get();
    if weight <= 0.
        || regs[REG_TEXTURE0_DIMENSIONS] != 0x0080_0040
        || !matches!(regs[REG_VERTEX_COUNT], 8838 | 108)
    {
        return None;
    }
    let m = &vs.float_uniforms;
    if m[89] != [0., 0., -1., 0.] || m[87][0] >= 0. {
        return None;
    }
    let mut horizontal = m[87];
    horizontal[2] += 0.23 * weight * horizontal[0].abs();
    // The second half of the material is the wireframe variant. A long
    // unlock sequence can toggle it repeatedly as the lines advance.
    let mut texture = m[11];
    if CATHEDRAL.get() && texture == [1., 0., 0., -0.5] {
        texture[3] = 0.;
    }
    Some([(87, horizontal), (11, texture)])
}

fn covers_map(
    inverse: f32,
    dimensions: u32,
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &[[zakuro_gpu::shader::Vec4; 16]],
) -> bool {
    // Check strip, its icon, and the wider Enter/Up arrow. The texture
    // address changes when loading a new area. Exclude particle sprites.
    let height = match dimensions {
        0x0100_0040 | 0x0040_0040 => 48.,
        0x0100_0080 => 120.,
        _ => return false,
    };
    let a = vertices[0][0];
    let b = vertices[1][0];
    if (a[1] - b[1] - height).abs() > 0.1 || a[0] != b[0] || a[2] != b[2] {
        return false;
    }
    // The top camera is rotated. Its second row runs right to left.
    let m = &vs.float_uniforms;
    let aspect = BASE / inverse;
    let sy = 360_f32.max(640. / aspect);
    let sx = sy * aspect;
    let (mut l, mut t, mut r, mut bottom) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for vertex in vertices {
        let [x, y, z, _] = vertex[0];
        let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
        let w = dot(m[3]);
        if w <= 0. {
            return false;
        }
        let x = 640. - sx * dot(m[1]) / w;
        let y = 360. - sy * dot(m[0]) / w;
        l = l.min(x);
        r = r.max(x);
        t = t.min(y);
        bottom = bottom.max(y);
    }
    crate::map::FieldKeys::overlaps_chart(l, t, r, bottom)
}

// The frame grows and shrinks around its own pivot. Transform in projected
// coordinates on those draws too, before the fixed 400x240 sprite path.
fn notice_quad(inverse: f32, solid: bool, m: &[[f32; 4]], vertices: &mut [[[f32; 4]; 16]]) -> bool {
    let depth = vertices[0][0][2] * 256.;
    let color = vertices[0][1];
    if solid
        && depth == 250.
        && vertices[0][0][..2] == [-22., -8.]
        && vertices[3][0][..2] == [422., 248.]
        && color[..3] == [0.; 3]
        && color[3] <= 0.502
        && m[1] == [-0.005, 0., 0., 1.]
    {
        NOTICE.set(true);
        for v in vertices {
            v[1][3] = 0.;
        }
        return true;
    }
    if !NOTICE.get() || !matches!(depth, 245. | 237. | 235. | 205.) || m[3] != [0., 0., 0., 1.] {
        return false;
    }
    let [a, _, _, tx] = m[1];
    let [_, b, _, ty] = m[0];
    if a >= 0. || b >= 0. {
        return false;
    }
    let fit = inverse.min(BASE / WIDE);
    // Keep the artwork within the left half even on its widest bounce.
    // Use the inset inside its border for slightly larger localized text.
    let scale = if depth == 205. { 0.57 } else { 0.52 };
    for v in vertices {
        let p = &mut v[0];
        p[0] = ((a * p[0] + tx) * scale * fit + 0.50 * fit - tx) / a;
        p[1] = ((b * p[1] + ty) * scale * (fit / inverse) - ty) / b;
        if depth == 245. {
            v[1][3] *= 1.14;
        }
    }
    true
}

// Keep the native Partner selector, Assist meter and wallet. The positions
// here and on the host command rail share the same centred 1280x720 plane.
fn camp_party_quad(
    inverse: f32,
    tex: u32,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    [l, t, r, b]: [f32; 4],
) -> bool {
    let z = vertices[0][0][2] * 256.;
    let fit = inverse.min(BASE / WIDE) * INTERFACE.get() / 3.;
    let rows = CAMP_VIEW.get().max(5);
    let (x, y, s, ox, oy) =
        if l >= 259. && t >= 0. && b <= 19. && matches!(z, 240. | 245.) && tex != 0x0080_0040 {
            (31., 378., 2.72, 259., 1.)
        } else if t >= 219. && b <= 239. && r <= 166. && matches!(z, 54. | 55.) {
            (31., 324., 2.32, 12., 220.)
        } else if r <= 175. && t >= 0. && b <= 220. && matches!(z, 50. | 60. | 65. | 256.) {
            let s = (274. / (18. * rows as f32 + 18.)).min(2.15);
            (31., 38., s, 4., 2.)
        } else {
            return false;
        };
    // Records has no command strip. Let the party, Assist and money
    // occupy the same height as the five results beside them.
    let (x, y, s) = if PLAY_LOG.get() {
        let size = (332. / (18. * rows as f32 + 18.)).min(2.82);
        match ox {
            259. => (75., 524., 3.38),
            12. => (75., 456., 2.9),
            _ => (75., 107., size),
        }
    } else {
        (x, y, s)
    };
    for v in vertices {
        let p = &mut v[0];
        p[0] = 200. + (x + (p[0] - ox) * s - 640.) * fit;
        p[1] = 120. + (y + (p[1] - oy) * s - 360.) * fit / inverse;
    }
    true
}

// The HUD uses plates which extend left of the original screen. Cut
// the UV at the same point as the geometry, or Lv runs into its digits.
fn trim_left(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]], l: f32, r: f32) {
    if l >= 0. || r <= l {
        return;
    }
    let mut u = [0.; 2];
    for v in vertices.iter() {
        u[usize::from(v[0][0] == r)] = v[2][0];
    }
    for v in vertices {
        let x = v[0][0].max(0.);
        v[2][0] += (x - v[0][0]) * (u[1] - u[0]) / (r - l);
        v[0][0] = x;
    }
}

// Keep partner names, portraits and native page tabs at their original
// size. Lv, Next and HP fit on one line above the three-line biography.
fn partner_quad(
    inverse: f32,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    [l, t, r, b]: [f32; 4],
) -> bool {
    use crate::controls::{PARTNER_LEFT, PARTNER_WIDTH};
    let z = vertices[0][0][2] * 256.;
    if z == 125. {
        // All the portrait tiles share the same right edge at guest x=400.
        // Preserve overdraw, relative offsets and the slide between poses.
        let scale = inverse.min(1.);
        for v in vertices {
            v[0][0] = 400. + (v[0][0] - 400.) * scale;
            v[0][1] = 240. + (v[0][1] - 240.) * scale / inverse;
        }
        return true;
    }
    if !PARTNER_DETAILS.get() {
        return false;
    }
    let scale = inverse.min(BASE / WIDE) / inverse * INTERFACE.get() / 3.;
    let (inset, ui) = crate::controls::partner_layout(400. / inverse, 240., scale);
    // The original Next caption sits behind Asahi's coat. Keep the
    // native rail and group its three labels under the selector.
    if z == 127. && t >= 219. && b <= 235. && l >= 0. && r <= 400. {
        let (base, origin) = if l < 100. {
            (0., 16.)
        } else if l < 300. {
            (0.5, 200.)
        } else {
            (1., 384.)
        };
        for v in vertices {
            let p = &mut v[0];
            // The rail uses the guest scale, including the vertical
            // inset of the 5:3 image at 16:10. Keep the tabs isotropic.
            let rail = inverse.min(1.) / inverse;
            let tab = rail.min(3.2 * ui);
            let x = PARTNER_LEFT as f32 + 58. + base * (PARTNER_WIDTH - 136) as f32;
            p[0] = (inset + x * ui + (p[0] - origin) * tab) * inverse;
            p[1] = 120. + 106. * rail + (p[1] - 226.) * tab;
        }
        return true;
    }
    let vitals = t >= 38. && b <= 79. && r <= 181. && matches!(z, 35. | 40.);
    let bio = t >= 85. && b <= 178. && r <= 247. && matches!(z, 25. | 130.);
    if bio && PARTNER_TEXT.get() {
        for v in vertices {
            v[0][0] = 0.;
        }
        return true;
    }
    if !(vitals || bio) {
        return false;
    }
    trim_left(vertices, l, r);
    for v in vertices {
        let p = &mut v[0];
        let (x, y) = if bio {
            // Fallback for a missing or unrecognized message record.
            let k = 126. / 72.;
            ((p[0] - 2.) * k, 148. + (p[1] - 85.) * k)
        } else {
            let (x, y) = if t >= 60. {
                (p[0] + 182., p[1] - 61.)
            } else {
                (p[0], p[1] - if l >= 55. { 42. } else { 38. })
            };
            let k = PARTNER_WIDTH as f32 / 278.;
            (x * k, 103. + y * k)
        };
        p[0] = (inset + (PARTNER_LEFT as f32 + x) * ui) * inverse;
        p[1] = 120. + (y - 360.) * ui;
    }
    true
}

fn journal_quad(
    inverse: f32,
    solid: bool,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    t: f32,
    b: f32,
) {
    use crate::journal::{layout, BODY_H, LEFT, TOP};
    let ui = inverse.min(BASE / WIDE) / inverse * INTERFACE.get() / 3.;
    let (inset, ui, paper) = layout(400. / inverse, 240., ui);
    let left = inset + LEFT as f32 * ui;
    let top = 120. + (TOP as f32 - 360.) * ui;
    let scale = paper / 400.;
    // The body occupies guest y=84..219. Add leading between its lines,
    // keeping each glyph, page arrow and stamp uniformly scaled. Only the
    // solid paper behind the text needs to grow to the new bounds.
    let space = BODY_H as f32 * ui - 240. * scale;
    let row = |y: f32| ((y - 84.) / 135.).clamp(0., 1.) * space;
    let stamp = t == 193. && b == 249.;
    let offset = if stamp {
        space + 8. * scale
    } else if t >= 219. {
        space
    } else if t >= 84. {
        row((t + b) * 0.5)
    } else {
        0.
    };
    for v in vertices {
        let p = &mut v[0];
        let x = if solid {
            p[0].clamp(0., 400.)
        } else if stamp {
            p[0] - 8.
        } else {
            p[0]
        };
        p[0] = (left + x * scale) * inverse;
        p[1] = top + p[1] * scale + if solid { row(p[1]) } else { offset };
    }
}

// Position the guest's stat rows between the list and the portrait.
fn book_quad(
    inverse: f32,
    tex: u32,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    [l, t, r, b]: [f32; 4],
) -> bool {
    use crate::controls::{
        book_layout, data_layout, BOOK_ART_X, BOOK_STATS_X, DATA_ART_X, DATA_STATS_X,
    };
    let z = vertices[0][0][2] * 256.;
    let data = BOOK.get() == BookPage::Data;
    let art = z == 125. && (tex == 0x0100_0100 || (data && tex == 0x0200_0100));
    // The Mido nameplate shares these coordinates but uses depth zero.
    let sheet = t >= 35. && b <= 219. && r <= 215. && matches!(z, 32. | 33. | 35. | 40.);
    let nav = data && z == 127. && t >= 219. && b <= 235. && l >= 0. && r <= 400.;
    let rail = data && ((z == 127. && l < 0. && r > 400.) || (z == 0. && t >= 11. && b <= 33.));
    if !art && !sheet && !nav && !rail {
        return false;
    }
    if data && art {
        return guest_portrait(inverse, vertices);
    }
    let ui = inverse.min(BASE / WIDE) / inverse * INTERFACE.get() / 3.;
    let (inset, ui) = if data {
        data_layout(400. / inverse, 240., ui)
    } else {
        book_layout(400. / inverse, 240., ui)
    };
    let art_x = if data { DATA_ART_X } else { BOOK_ART_X } as f32;
    let unit = 1. / inverse.max(1.);
    let ceiling = 120. - 86. * unit;
    let ground = 120. + 99. * unit;
    if rail {
        let center = vertices.iter().map(|v| v[2][0]).sum::<f32>() * 0.25;
        for v in vertices {
            let p = &mut v[0];
            p[1] = if p[1] <= 35. {
                ceiling + (p[1] - 34.) * unit
            } else {
                ground + (p[1] - 219.) * unit
            };
            if z == 0. {
                p[0] = (inset + (p[0] - 12.) * unit) * inverse;
            } else if inverse < 1. && t != 33. {
                v[2][0] = center + (v[2][0] - center) * inverse;
            }
        }
        return true;
    }
    if nav {
        // The guest puts Next under the portrait. Keep all three glyph
        // groups left of the lowest split tile (Senri's foot at x=98).
        let safe = 400. / inverse - (400. - 98.);
        let offset = inset.min((safe - 126.).max(0.));
        let scale = unit.min((safe - offset) / 126.);
        let (anchor, origin) = if l < 100. {
            (4., 16.)
        } else if l < 300. {
            (63., 200.)
        } else {
            (122., 384.)
        };
        for v in vertices {
            v[0][0] = (offset + (anchor + v[0][0] - origin) * scale) * inverse;
            v[0][1] = ground + 8. * unit + (v[0][1] - 227.) * scale;
        }
        return true;
    }
    if sheet {
        // The guest continues drawing its left-aligned stats over the
        // returning host. Our middle column would cover Mido's face.
        if BOOK.get() == BookPage::Leaving {
            for v in vertices {
                v[0][0] = 0.;
            }
            return true;
        }
        trim_left(vertices, l, r);
        let x = if data { DATA_STATS_X } else { BOOK_STATS_X } as f32;
        // Move each row as a unit. Scaling its icons, font and plates
        // separately along y would stretch every guest glyph.
        let quote = BOOK.get() == BookPage::Quote;
        // (source left, source width, source top, destination top).
        // Keep the resistance glyphs square and the five gauges evenly
        // spaced. A summon quote replaces the list with a second column.
        let (start, span, origin, top) = if t < 60. {
            (0., 181., 38., 116.)
        } else if t < 80. {
            (4., 186., 61., 166.)
        } else if t < 112. {
            (8., 154., 80., 216.)
        } else if t < 192. {
            let row = ((t - 112.) / 16.).floor();
            (
                0.,
                180.,
                112. + 16. * row,
                if quote { 116. } else { 306. } + row * 46.,
            )
        } else if t < 205. {
            (0., 181., 192., if quote { 306. } else { 540. })
        } else {
            (0., 181., 205., if quote { 338. } else { 584. })
        };
        let gutter = if data { 8. } else { 16. };
        let scale = (art_x - x - gutter) / span;
        let left = if quote && !(112. ..192.).contains(&t) {
            42.
        } else {
            x
        };
        for v in vertices {
            let p = &mut v[0];
            let y = if t >= 42. && b <= 59. && l >= 55. {
                p[1] - 4.
            } else {
                p[1]
            };
            let dx = left + (p[0] - start) * scale;
            let dy = top + (y - origin) * scale;
            p[0] = (inset + dx * ui) * inverse;
            p[1] = 120. + (dy - 360.) * ui;
        }
    } else {
        let left = inset + art_x * ui;
        let width = 400. / inverse - left - inset;
        let single = r - l == 256. && b - t == 256.;
        // The cursor moves before the old sprite retires. Use the new
        // bounds only when the next sheet enters from the right.
        if single && (l >= 390. || BOOK_BUST.get().is_none()) {
            BOOK_BUST.set(BOOK_SELECTION.get());
        }
        let (origin, top, w, h, cropped, framed) =
            if let Some([x, y, x1, y1]) = BOOK_BUST.get().filter(|_| single) {
                let at = if (146. ..196.).contains(&l) { l } else { 146. };
                (at + x, t + y, x1 - x, y1 - y, y1 >= 254., false)
            } else if let Some(BookPose {
                bounds: [x, y, x1, y1],
                framed,
                ..
            }) = BOOK_SPLIT.get().filter(|_| !single)
            {
                (x, y, x1 - x, y1 - y, y1 >= 239., framed)
            } else {
                (98., -16., 304., 256., true, false)
            };
        // The title and page rails follow the guest 5:3 safe area.
        // Align paintings truncated at either end with the same rails,
        // including when the host screen is taller than the source.
        let fit = 1. / inverse.max(1.);
        let ceiling = 120. - 88. * fit;
        let floor = 120. + 99. * fit;
        let (zoom, cap) = if framed {
            let height = floor - ceiling;
            let zoom = ((width - 22.) / w.max(1.)).clamp(height / 256., height / 192.);
            (zoom, ceiling)
        } else {
            let zoom = ((width - 9.) / w.max(1.))
                .min(171. * fit / h.max(1.))
                .min(1.12);
            (
                zoom,
                if cropped {
                    floor - h * zoom
                } else {
                    (ceiling + floor - h * zoom) * 0.5
                },
            )
        };
        let edge = left + (width - w * zoom).max(0.) * if framed { 0.50 } else { 0.12 };
        return project_portrait(
            vertices,
            [origin, top, b - t],
            [edge, cap, floor, zoom],
            inverse,
        );
    }
    true
}

fn project_portrait(
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    [origin, top, tile_h]: [f32; 3],
    [edge, cap, floor, zoom]: [f32; 4],
    inverse: f32,
) -> bool {
    let bottom = top + (floor - cap) / zoom;
    let slope = (vertices[3][2][1] - vertices[0][2][1]) / tile_h.max(1.);
    for v in vertices {
        let y = v[0][1].min(bottom);
        v[2][1] += (y - v[0][1]) * slope;
        let p = &mut v[0];
        p[0] = (edge + (p[0] - origin) * zoom) * inverse;
        p[1] = cap + (y - top) * zoom;
    }
    true
}

// The 3DS composes the painting at the right edge of a 400x240 viewport.
// Preserve the entire pose, including all tile offsets, entrance animation,
// the screen crop and the depth order against the nameplate and stat rows.
// Neither the current menu nor an incoming unit gets to resize the picture.
fn guest_portrait(inverse: f32, vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) -> bool {
    for v in vertices {
        v[0][0] = 400. + (v[0][0] - 400.) * inverse;
    }
    true
}

fn swap_quad(
    inverse: f32,
    tex: u32,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    [l, t, r, b]: [f32; 4],
) -> bool {
    let z = vertices[0][0][2] * 256.;
    if z == 125. && matches!(tex, 0x0100_0100 | 0x0200_0100) {
        return guest_portrait(inverse, vertices);
    }
    let stats = t >= 35. && b <= 219. && r <= 215. && z <= 40.;
    let status = z == 45. && l >= 300. && t >= 200. && b <= 219.;
    let title = t >= 10. && b <= 35. && z == 0. && r < 350.;
    let rail = z == 127. && (t >= 219. || b <= 35.);
    if z == 127. && l <= 0. && r >= 400. && t == 33. && b == 219. {
        // The translucent sheet lives between the rails, independently of
        // the art and its entrance offset. Fill the space behind both rails.
        for v in vertices {
            v[0][1] = if v[0][1] < 120. { 0. } else { 240. };
        }
        return true;
    }
    let fusion = MATERIALS.get() || INHERITANCE.get();
    let ui = inverse.min(BASE / WIDE) / inverse * INTERFACE.get();
    let sheet_ui = ui;
    let fit = DETAIL
        .get()
        .then(|| crate::controls::sheet_layout(400. / inverse, 240., ui / 3., fusion));
    let ui = fit.as_ref().map_or(ui, |f| f.scale * 3.);
    let (inset, grid_top) = crate::controls::party_origin(400. / inverse, 240., ui / 3.);
    let column = fit.as_ref().filter(|f| f.separate).map(|f| {
        let k = (f.left / 210.).min(0.90);
        ((f.left - 190. * k) * 0.5, k)
    });
    let left = match column {
        Some((x, _)) => x - crate::controls::PARTY_X as f32 * ui / 3.,
        None => fit.as_ref().map_or(inset, |f| f.left),
    } * inverse;
    // The guest draws the parent number, Result and New on the cyan
    // strip above the name. Keep both strips behind the portrait.
    if fusion && t < 10. && b <= 14. && matches!(z, 0. | 120. | 127.) {
        for v in vertices {
            let p = &mut v[0];
            p[0] = if z == 127. {
                if p[0] < 200. {
                    0.
                } else {
                    400.
                }
            } else {
                left + (10. + p[0] - 36.) * ui * inverse
            };
            p[1] *= ui;
        }
        return true;
    }
    if !(stats || status || title || rail) {
        return false;
    }
    let x0 = crate::controls::PARTY_X as f32;
    let caption = if fusion { 13. * ui } else { 0. };
    let trim = if fusion { ui } else { sheet_ui };
    let head = 17. * trim;
    let foot = if fusion {
        ui
    } else {
        trim * crate::controls::PARTY_FOOT / (16. * 3.)
    };
    let detail = DETAIL.get();

    // The game uses different margins for its Lv / Next, HP / MP,
    // resistance and parameter strips. Align their visible spans to the
    // picker, preserving the shared coordinates of gauges and numbers.
    let (origin, span) = if detail || status {
        (0., 190.)
    } else if t < 60. {
        (0., 181.)
    } else if t < 80. {
        (4., 186.)
    } else if t < 112. {
        (8., 154.)
    } else if t < 198. {
        (0., 180.)
    } else {
        (0., 190.)
    };
    // The moving highlight on a capped stat is normally clipped by a
    // guest scissor. Keep it inside its track after moving either tab.
    let glint = z == 35.
        && tex == 0x0100_0100
        && (117. ..=181.).contains(&t)
        && r - l == 46.
        && b - t == 5.;
    let (start, end) = if glint {
        (68., 168.)
    } else {
        (origin, r.max(origin))
    };
    // Trim both the quad and the UV while a plate slides in from the left.
    if stats && (l < start || r > end) && r > l {
        let mut u = [0.; 2];
        for v in vertices.iter() {
            u[usize::from(v[0][0] == r)] = v[2][0];
        }
        for v in vertices.iter_mut() {
            let x = v[0][0].clamp(start, end);
            v[2][0] += (x - v[0][0]) * (u[1] - u[0]) / (r - l);
            v[0][0] = x;
        }
    }
    // At ultrawide widths the vertical guest stat sheet fits alongside
    // the list. Keep the source glyphs, bars and glint at one scale.
    if let Some((x, k)) = column.filter(|_| stats || status) {
        for v in vertices {
            let p = &mut v[0];
            let (u, v) = if status {
                (155. + p[0] - 348., 195. + p[1] - 210.)
            } else {
                (p[0].max(0.), p[1])
            };
            p[0] = (x + u * k) * inverse;
            p[1] = 120. + (v - 128.) * k;
        }
        return true;
    }
    if (stats || status) && !detail {
        let end = grid_top + (crate::controls::PICKER_HELP - 7) as f32 * ui / 3.;
        let start = head + 5. + (240. - 720. * ui / 3. - grid_top);
        let sx = crate::controls::PICKER_WIDTH as f32 / span * ui / 3.;
        let sy = (end - start) / 181.;
        for v in vertices {
            let p = &mut v[0];
            let (x, y) = if status {
                (157. + p[0] - 348., p[1])
            } else {
                let y = if ((42. ..=43.).contains(&t) && b <= 59.) || (60. ..80.).contains(&t) {
                    p[1] - 4.
                } else if (80. ..112.).contains(&t) {
                    112. + (p[1] - 112.) * 1.125
                } else {
                    p[1]
                };
                ((p[0] - origin).max(0.), y)
            };
            // Distribute rows across the gap above the picker, but
            // keep the glyphs and affinity icons square within each cell.
            // The long backing plates and the animated gauges span the row.
            let row_scale = if (80. ..112.).contains(&t) { 1.125 } else { 1. };
            let glyph = !glint && (status || (r - l <= 32. && b - t <= 22.));
            let (dx, dy) = if glyph {
                let k = sx.min(sy * row_scale);
                let cx = (l.max(origin) + r) * 0.5;
                let cy = (t + b) * 0.5;
                (
                    x * sx + (p[0] - cx) * (k - sx),
                    (y - 38.) * sy + (p[1] - cy) * (k - sy * row_scale),
                )
            } else {
                (x * sx, (y - 38.) * sy)
            };
            p[0] = left + (x0 * ui / 3. + dx) * inverse;
            p[1] = start + dy;
        }
        return true;
    }
    for v in vertices {
        let p = &mut v[0];
        if rail && l <= 0. && r >= 400. {
            p[0] = if p[0] < 200. { 0. } else { 400. };
            p[1] = if t >= 219. {
                if INHERITANCE.get() {
                    240.
                } else if !fusion && p[1] >= 234. {
                    243.
                } else {
                    240. + (p[1] - 235.) * foot
                }
            } else {
                caption + (p[1] - 11.) * head / 24.
            };
        } else if rail {
            // Group the three page indicators below the controls. The
            // right side of both strips belongs to the guest artwork.
            let at = if l < 100. {
                10. + (p[0] - 16.)
            } else if l < 300. {
                79. + (p[0] - 200.)
            } else {
                148. + (p[0] - 384.)
            };
            p[0] = left + at * inverse * foot;
            p[1] = if INHERITANCE.get() {
                240.
            } else {
                240. + (p[1] - 235.) * foot
            };
        } else if title {
            p[0] = left + (x0 / 3. + (p[0] - 22.) * 0.8) * inverse * trim;
            p[1] = caption + head * 0.47 + (p[1] - 21.5) * trim * 0.8;
        } else {
            use crate::controls::{INHERIT_WIDTH, PARTY_SHEET};
            // Keep each stat, including its icons and moving gauge, at a
            // uniform scale. Both columns end at the list's right edge.
            let w = if fusion {
                INHERIT_WIDTH
            } else {
                (PARTY_SHEET - 10) / 2
            } as f32;
            let column_x = x0 + w + 10.;
            let (x, y) = if status {
                let k = w / 180.;
                (column_x + (p[0] - 348.) * k, 256. + (p[1] - 210.) * k)
            } else if (112.0..192.0).contains(&t) {
                let k = w / 180.;
                let row = ((t - 112.) / 16.).floor();
                (
                    column_x + p[0].max(0.) * k,
                    62. + row * 35. + (p[1] - 112. - 16. * row) * k,
                )
            } else {
                let k = w / 190.;
                let (src, dst) = if t >= 205. {
                    (205., 249.)
                } else if t >= 192. {
                    (192., 224.)
                } else if t >= 80. {
                    (80., 156.)
                } else if t >= 60. {
                    (61., 107.)
                } else if t >= 42. && b <= 59. && l >= 55. {
                    (42., 62.)
                } else {
                    (38., 62.)
                };
                (x0 + p[0].max(0.) * k, dst + (p[1] - src) * k)
            };
            p[0] = left + x * inverse * ui / 3.;
            p[1] = 120. + (y - 360.) * ui / 3.;
        }
    }
    true
}

// Observe the lower HUD's own portrait UVs before its render target is
// discarded. Horizontal entrances move the four frames, so only accept
// settled slots. A new leader starts the group (there may be empty slots).
pub fn take_faces() -> [Option<[u8; 2]>; 4] {
    FACE_SLOTS.take()
}
fn party_face(vertices: &[[zakuro_gpu::shader::Vec4; 16]]) {
    let [x, y, z, _] = vertices[0][0];
    let [r, b, _, _] = vertices[3][0];
    if z != 235. / 256. || y != 32. || b != 177. || r - x != 91. {
        return;
    }
    let Some(slot) = [-4., 75., 154., 233.].iter().position(|&l| l == x) else {
        return;
    };
    let [u, v, _, _] = vertices[0][2];
    if vertices[3][2][0] - u != 91. / 256. || vertices[3][2][1] - v != 145. / 256. {
        return;
    }
    let mut group = if slot == 0 {
        [None; 4]
    } else {
        FACE_SLOTS.get()
    };
    group[slot] = Some([(256. * u) as u8, (256. * v) as u8]);
    FACE_SLOTS.set(group);
}

// Press Turn uses absolute vertices for paint and type, but translated
// local coordinates for each diamond, its glyph and the animated flare.
// Transform all three about the viewport corner, preserving their motion.
fn turn_quad(
    inverse: f32,
    addr: u32,
    dimensions: u32,
    m: &[[f32; 4]],
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) -> bool {
    let [x, y, z, _] = vertices[0][0];
    let [r, b, _, _] = vertices[3][0];
    let depth = z * 256.;
    let paint = depth == 255.
        && y == 0.
        && b == 57.
        && vertices[0][2][1] == 199. / 256.
        && vertices[3][2][1] == 1.;
    let label = depth == 245. && x == 343. && y == 10. && r - x == 64. && b - y == 64.;
    let base = dimensions == 0x0100_0100;
    if base && ((paint && m[1] == [-0.005, 0., 0., 1.]) || label) {
        TURN_SHEET.set(Some(addr));
    }
    let icon = depth == 254. && x == -r && y == -b && (-48. ..0.).contains(&x);
    // The expanding ring and burst live on a second 128px effects
    // sheet. Only use them with a turn marker in this submission.
    let [u, v, _, _] = vertices[0][2];
    let effect = dimensions == 0x0080_0080
        && icon
        && y == x
        && u == 0.
        && ((x == -21. && v == 86. / 128.) || (x == -32. && v == 0.));
    let Some(sheet) = TURN_SHEET.get() else {
        return false;
    };
    if !(effect || (base && addr == sheet && (paint || label || icon))) {
        return false;
    }
    // The flare rotates about a translated origin. Apply corner scaling
    // in screen space and map back through the full 2x2 sprite basis.
    let [a, b, _, tx] = m[1];
    let [c, d, _, ty] = m[0];
    let det = a * d - b * c;
    if det.abs() < 1e-12 {
        return false;
    }
    let kx = 0.76 * INTERFACE.get() * inverse.min(1.);
    let ky = kx / inverse;
    for v in vertices {
        let [u, w, _, _] = v[0];
        let dx = (a * u + b * w + tx + 1.) * (kx - 1.);
        let dy = (c * u + d * w + ty - 1.) * (ky - 1.);
        v[0][0] += (d * dx - b * dy) / det;
        v[0][1] += (a * dy - c * dx) / det;
    }
    true
}

/// The game's orthographic top matrix is pivoted. Its second row maps
/// horizontal pixel positions to 1 - x/200. Screen captures, scene resolves
/// and fades need the whole viewport. Text and sprites use a centred plane.
pub fn overlay(
    inverse: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    if vertices.len() != 4 {
        return;
    }
    let dimensions = regs[REG_TEXTURE0_DIMENSIONS];
    // XP digits each use their own translated orthographic matrix. The
    // partner tally is in a separate band below the cards.
    if RESULT_SLIDE.get().is_some() && dimensions == 0x0080_0040 && vertices[0][0][2] == 105. / 256.
    {
        let m = &vs.float_uniforms;
        let cx = 200. * (1. - m[1][3]);
        let cy = 120. * (1. - m[0][3]);
        if cy < 130. && m[1][0] < 0. && m[0][1] < 0. {
            let slot = ((cx - 57.5) / 95.).round().clamp(0., 3.);
            let (x, y) = result_origin(slot, 0.);
            for v in vertices {
                let p = &mut v[0];
                let px = x + (cx - 19. - slot * 95. - p[0] * 200. * m[1][0]) * RESULT_SCALE;
                let py = y + (cy - 40. - p[1] * 120. * m[0][1]) * RESULT_SCALE;
                result_point(p, inverse, px, py);
                p[0] = (p[0] - cx) / (-200. * m[1][0]);
                p[1] = (p[1] - cy) / (-120. * m[0][1]);
            }
            return;
        }
    }
    if dimensions == 0x0100_0080 && SWAP.get() && vs.float_uniforms[1] == [-0.00625, 0., 0., 1.] {
        party_mark(vertices);
    }
    if matches!(dimensions, 0x0100_0100 | 0x0080_0080) && regs[REG_TEXTURE_CONFIG] & 1 != 0 {
        let m = &vs.float_uniforms[..];
        if m[1] == [-0.00625, 0., 0., 1.] {
            if dimensions == 0x0100_0100 {
                party_face(vertices);
            }
        } else if turn_quad(
            inverse,
            regs[zakuro_gpu::registers::REG_TEXTURE0_ADDRESS],
            dimensions,
            m,
            vertices,
        ) {
            return;
        }
    }
    if CATHEDRAL.get()
        && notice_quad(
            inverse,
            regs[REG_TEXTURE_CONFIG] & 1 == 0,
            &vs.float_uniforms[..],
            vertices,
        )
    {
        return;
    }
    if vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        if WORLD.get()
            && regs[REG_TEXTURE0_DIMENSIONS] == 0x0080_0020
            && regs[REG_TEXTURE_CONFIG] & 1 != 0
        {
            let [x, y, z, _] = vertices[0][0];
            let end = vertices[3][0];
            let m = &vs.float_uniforms;
            let dot = |v: [f32; 4], x: f32| v[0] * x + v[1] * y + v[2] * z + v[3];
            let w = dot(m[3], x);
            if w > 0. && y - end[1] > 100. && ((end[0] - x) - 4. * (y - end[1])).abs() < 1. {
                let cx = 200. - 200. * dot(m[1], x + 0.37 * (end[0] - x)) / w;
                let top = 120. - 120. * dot(m[0], x) / w;
                if (21.0..180.0).contains(&top) {
                    TOKYO_SIGN.set(Some((cx, top)));
                }
            }
        }
        if regs[REG_TEXTURE_CONFIG] & 1 != 0
            && covers_map(
                inverse,
                regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS],
                vs,
                vertices,
            )
        {
            SIGN_OVER_MAP.set(true);
        }
        return;
    }

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
    );
    for v in &*vertices {
        min_x = min_x.min(v[0][0]);
        max_x = max_x.max(v[0][0]);
        min_y = min_y.min(v[0][1]);
        max_y = max_y.max(v[0][1]);
    }
    if QUEST.get() {
        let depth = vertices[0][0][2] * 256.;
        if (115. ..=155.).contains(&depth) {
            journal_quad(
                inverse,
                regs[REG_TEXTURE_CONFIG] & 1 == 0,
                vertices,
                min_y,
                max_y,
            );
            return;
        }
    }
    if CAMP_VIEW.get() != 0
        && camp_party_quad(inverse, dimensions, vertices, [min_x, min_y, max_x, max_y])
    {
        return;
    }
    // Lift only the two layers carrying the target nameplate and its
    // leader line. Keep the anchor on the selected monster stationary.
    let z = vertices[0][0][2];
    // Mapper has its own remappable Close control. The guest draws its
    // fixed B prompt in three passes, sliding them up from below the screen.
    // Only omit those passes while the full map owns the controls.
    if MAPPER.get() > 0 && min_y >= 219. {
        let height = max_y - min_y;
        let solid = regs[REG_TEXTURE_CONFIG] & 1 == 0;
        let glyph = !solid && z == 55. / 256. && min_x >= 64. && height == 16.;
        let badge = !solid
            && z == 225. / 256.
            && dimensions == 0x0200_0080
            && max_x <= 64.
            && matches!(height, 16. | 17.);
        let plate =
            solid && z == 235. / 256. && min_x <= 0. && max_x >= 400. && matches!(height, 17. | 2.);
        if glyph || badge || plate {
            for vertex in vertices {
                vertex[0][0] = 0.;
            }
            return;
        }
    }
    if TARGETING.get() && (z == 191. / 256. || z == 190. / 256.) {
        for v in vertices.iter_mut() {
            let p = &mut v[0];
            p[1] -= 14. * ((p[1] - 176.) / 26.).clamp(0., 1.);
        }
    }
    if z == 235. / 256. && min_y == 219. && max_y == 236. && min_x <= 0. && max_x >= 400. {
        BATTLE_INFO.set(true);
    }
    let solid = regs[REG_TEXTURE_CONFIG] & 1 == 0;
    if RESULT_SLIDE
        .get()
        .is_some_and(|slide| result_quad(inverse, slide, vertices, [min_x, min_y, max_x, max_y]))
    {
        return;
    }
    if SWAP.get()
        && swap_quad(
            inverse,
            regs[REG_TEXTURE0_DIMENSIONS],
            vertices,
            [min_x, min_y, max_x, max_y],
        )
    {
        return;
    }
    if PARTNERS.get() && partner_quad(inverse, vertices, [min_x, min_y, max_x, max_y]) {
        return;
    }
    if BOOK.get() != BookPage::Closed
        && book_quad(inverse, dimensions, vertices, [min_x, min_y, max_x, max_y])
    {
        return;
    }
    // The field's upper banner uses a split black plate and a two-pixel rule.
    if solid && min_y == 0. && max_y == 22. && max_x == 150. {
        FIELD_BANNER.set(true);
    }
    // The relic count box slides in from the right. Include the slide, not just
    // its resting x. The total underneath is updated while the plate stays up.
    if solid && min_y == 39. && max_y == 51. && min_x >= 259. && (max_x - min_x - 128.).abs() < 1. {
        RELIC.set(true);
    }
    if let Some((cx, top)) = TOKYO_SIGN.get() {
        // Only relocate the destination strip, its "next" tab, and the
        // actual guest text. Other HUD sprites can share the bottom band.
        let plate = solid && min_y == 219. && max_y == 236. && min_x <= 0. && max_x >= 400.;
        let badge = !solid
            && min_y >= 219.
            && max_y == 236.
            && max_x <= 64.
            && regs[REG_TEXTURE0_DIMENSIONS] == 0x0200_0080;
        let glyph = !solid && min_y == 219. && max_y == 235. && min_x >= 69.;
        if badge || plate || glyph {
            if glyph {
                GLYPH_END.set(GLYPH_END.get().max(max_x));
            }
            let run = SIGN_WIDTH.get();
            let width = run.min(224.) + 14.;
            let sx = inverse.min(1.);
            let sy = 1. / inverse.max(1.);
            let half = width * 0.5 * sx;
            let center = cx.clamp(half + 2., 398. - half);
            for v in vertices {
                let pos = &mut v[0];
                pos[0] = if badge {
                    0.
                } else if plate {
                    if pos[0] < 0. {
                        center - half
                    } else {
                        center + half
                    }
                } else {
                    center - half + (7. + (pos[0] - 69.) * (224. / run).min(1.)) * sx
                };
                pos[1] = top + (pos[1] - 239.) * sy;
            }
            return;
        }
    }
    if inverse == 1. {
        return;
    }
    if inverse > 1. {
        // A 16:10 display is narrower than the original 5:3. Fit the
        // height of sprites instead of pushing the left/right HUD offscreen.
        // Leave vertical fades, postprocess passes and captures full-height.
        if max_y - min_y < 239. {
            for v in vertices {
                let y = v[0][1];
                if solid && (y <= 0. || y >= 240.) && max_y - min_y > 12. {
                    continue;
                }
                v[0][1] = 120. + (y - 120.) / inverse;
            }
        }
        return;
    }
    let full = min_x <= 0. && max_x >= 400.;
    if full {
        // Full-screen renders may be sampled sideways from the previous
        // render target. Only adjust the UV span of textured horizontal bars.
        if !solid && max_y - min_y < 239. {
            let center = vertices.iter().map(|v| v[2][0]).sum::<f32>() * 0.25;
            for v in vertices {
                v[2][0] = center + (v[2][0] - center) * inverse;
            }
        }
        return;
    }
    // Edge-anchored gradients continue right to the side of the window.
    // Grid effects and their scissors are already in viewport coordinates.
    if max_y - min_y > 238. && (max_x - min_x < 2. || max_x - min_x >= 400.) {
        return;
    }
    for v in vertices {
        let x = v[0][0];
        if solid && (x <= 0. || x >= 400.) && max_x - min_x > 12. {
            continue;
        }
        v[0][0] = 200. + (x - 200.) * inverse;
    }
}

#[cfg(test)]
mod planes {
    use super::*;
    use zakuro_gpu::{registers::REG_TEXTURE_CONFIG, shader::ShaderUnit};
    #[test]
    fn turn_effects_share_the_icon_center_across_aspects_and_expire() {
        for inverse in [BASE / TALL, 1., BASE / WIDE, BASE / ULTRA] {
            for percent in [70, 90, 100] {
                interface_size(percent);
                let mut m = [[0., -1. / 120., 0., 1.], [-1. / 200., 0., 0., 1.]];
                let mut q = [[[0.; 4]; 16]; 4];
                q[0][0] = [343., 10., 245. / 256., 1.];
                q[3][0] = [407., 74., 245. / 256., 1.];
                assert!(turn_quad(inverse, 11, 0x01000100, &m, &mut q));
                let mut center = None;
                for (size, addr, dims, angle) in [
                    (8., 11, 0x01000100, 0f32),
                    (16., 11, 0x01000100, 1.8),
                    (21., 12, 0x00800080, 0.),
                ] {
                    let (s, c) = angle.sin_cos();
                    m = [
                        [s / 120., -c / 120., 0., 1. - 16. / 120.],
                        [-c / 200., -s / 200., 0., 1. - 336. / 200.],
                    ];
                    q[0][0] = [-size, -size, 254. / 256., 1.];
                    q[3][0] = [size, size, 254. / 256., 1.];
                    q[0][2][1] = 86. / 128.;
                    assert!(turn_quad(inverse, addr, dims, &m, &mut q));
                    let x = (q[0][0][0] + q[3][0][0]) * 0.5;
                    let y = (q[0][0][1] + q[3][0][1]) * 0.5;
                    let pos = m.map(|r| r[0] * x + r[1] * y + r[3]);
                    let previous = center.get_or_insert(pos);
                    assert!(
                        (pos[0] - previous[0]).abs() < 1e-5 && (pos[1] - previous[1]).abs() < 1e-5
                    );
                }
                sync_hud(false, 0.);
                q[0][0] = [-21., -21., 254. / 256., 1.];
                q[3][0] = [21., 21., 254. / 256., 1.];
                assert!(!turn_quad(inverse, 12, 0x00800080, &m, &mut q));
            }
        }
        interface_size(100);
    }
    #[test]
    fn party_marks_follow_both_grids_and_expire_on_an_unmarked_draw() {
        let mark = |x: f32, y: f32| {
            let mut q = [[[0.; 4]; 16]; 4];
            q[0][0] = [x, y, 55. / 256., 1.];
            q[3][0] = [x + 24., y + 16., 55. / 256., 1.];
            q[0][2] = [0.5, 0.375, 0., 0.];
            q[3][2] = [0.59375, 0.5, 0., 0.];
            party_mark(&q);
        };
        mark(78., 32.);
        mark(157., 85.);
        mark(-1., 126.);
        mark(93., 126.); // still sliding
        assert_eq!(take_party_marks(), Some((1 << 1) | (1 << 6) | (1 << 8)));
        mark(81., 1.);
        mark(167., 25.);
        mark(15., 45.);
        assert_eq!(take_party_marks(), Some((1 << 1) | (1 << 6) | (1 << 8)));
        assert_eq!(take_party_marks(), None);
        let mut q = [[[0.; 4]; 16]; 4];
        q[0][0] = [0., 1., 105. / 256., 1.];
        q[3][0] = [8., 12., 105. / 256., 1.];
        party_mark(&q);
        assert_eq!(take_party_marks(), Some(0));
    }
    #[test]
    fn party_portraits_skip_empty_and_moving_slots() {
        let mut q = [[[0.; 4]; 16]; 4];
        for x in [-4., 74., 233.] {
            q[0][0] = [x, 32., 235. / 256., 1.];
            q[3][0] = [x + 91., 177., 235. / 256., 1.];
            q[0][2] = [111. / 256., 24. / 256., 0., 1.];
            q[3][2] = [202. / 256., 169. / 256., 0., 1.];
            party_face(&q);
        }
        assert_eq!(take_faces(), [Some([111, 24]), None, None, Some([111, 24])]);
        assert_eq!(take_faces(), [None; 4]);
    }
    #[test]
    fn cathedral_notice_tracks_the_animated_plate_and_expires_before_the_next_caption() {
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[0] = [0., -1. / 120., 0., 1.];
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        vs.float_uniforms[3] = [0., 0., 0., 1.];
        let regs = [0; 1024];
        let mut wash = [[[0.; 4]; 16]; 4];
        wash[0][0] = [-22., -8., 250. / 256., 1.];
        wash[3][0] = [422., 248., 250. / 256., 1.];
        wash[0][1][3] = 0.5;
        cathedral_dialogue(false);
        overlay(BASE / WIDE, &regs, &vs, &mut wash);
        assert_eq!(wash[0][1][3], 0.5);
        cathedral_dialogue(true);
        overlay(BASE / WIDE, &regs, &vs, &mut wash);
        assert_eq!(wash[0][1][3], 0.);
        for bounce in [1.05, 1.0000001, 0.975, 1.] {
            vs.float_uniforms[1] = [-0.005 * bounce, 0., 0., bounce];
            let mut frame = [[[0.; 4]; 16]; 4];
            frame[0][0] = [200., 120., 245. / 256., 1.];
            overlay(BASE / WIDE, &regs, &vs, &mut frame);
            let projected = bounce * (1. - frame[0][0][0] / 200.);
            assert!((projected - 0.5 * BASE / WIDE).abs() < 1e-5);
        }
        cathedral_dialogue(true);
        let mut glyph = [[[0.; 4]; 16]; 4];
        glyph[0][0] = [200., 120., 205. / 256., 1.];
        overlay(BASE / WIDE, &regs, &vs, &mut glyph);
        assert_eq!(glyph[0][0][0], 200.);
        cathedral_dialogue(false);
    }

    #[test]
    fn cathedral_keeps_head_and_glasses_solid_during_the_message_chain() {
        use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_VERTEX_COUNT};
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[89] = [0., 0., -1., 0.];
        vs.float_uniforms[87] = [-1.82, 0., 0., 0.];
        vs.float_uniforms[11] = [1., 0., 0., -0.5];
        let mut regs = [0; 1024];
        regs[REG_TEXTURE0_DIMENSIONS] = 0x0080_0040;
        sync_hud(false, 1.);
        for count in [8838, 108] {
            regs[REG_VERTEX_COUNT] = count;
            cathedral_dialogue(true);
            let [(87, projection), (11, material)] = mido(&regs, &vs).unwrap() else {
                panic!()
            };
            assert!(projection[2] > 0.);
            assert_eq!(material[3], 0.);
            cathedral_dialogue(false);
            assert_eq!(mido(&regs, &vs).unwrap()[1].1[3], -0.5);
        }
        sync_hud(false, 0.);
        assert!(mido(&regs, &vs).is_none());
    }

    #[test]
    fn reserve_cards_leave_both_payout_bands_untouched() {
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let draw = |top: f32, bottom: f32| {
            let mut quad =
                [(304., top), (381., top), (304., bottom), (381., bottom)].map(|(x, y)| {
                    let mut v = [[0.; 4]; 16];
                    v[0] = [x, y, 0.57421875, 1.];
                    v
                });
            overlay(BASE / WIDE, &[0; 1024], &vs, &mut quad);
            quad.map(|v| v[0])
        };
        let partner = draw(151., 167.);
        let item = draw(188., 206.);
        let card = draw(40., 147.);
        result_cards(Some(0.));
        let moved = draw(40., 147.);
        assert_eq!(draw(151., 167.), partner);
        assert_eq!(draw(188., 206.), item);
        result_cards(None);
        assert!(moved[1][0] < card[0][0]);
        let width = (moved[1][0] - moved[0][0]) * WIDE / BASE;
        let height = moved[2][1] - moved[1][1];
        assert!((width / height - 77. / 107.).abs() < 0.001);
        assert_eq!(draw(40., 147.), card);
    }
    #[test]
    fn party_stat_rows_line_up_with_the_picker_and_clip_the_glint() {
        use crate::controls::{PARTY_X, PICKER_WIDTH};
        use crate::game::{Page, View};
        let view = View {
            page: Page::Units,
            swap_sheet: true,
            ..Default::default()
        };
        swap_sheet(true);
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let w = (720. * aspect).round() as u32;
            for pct in [70, 90, 100] {
                interface_size(pct);
                let host =
                    crate::ui::layout::Fit::for_view(view, pct).layout((w, 720), aspect, false);
                let draw = |l: f32, t: f32, r: f32, b: f32| {
                    let mut q = [[[0.; 4]; 16]; 2];
                    q[0][0] = [l, t, 35. / 256., 1.];
                    q[1][0] = [r, b, 35. / 256., 1.];
                    q[1][2][0] = 1.;
                    assert!(swap_quad(BASE / aspect, 0x0100_0100, &mut q, [l, t, r, b]));
                    q.map(|p| (p[0][0] * w as f32 / 400., p[2][0]))
                };
                for [l, t, r, b] in [
                    [4., 61., 190., 79.],
                    [8., 80., 162., 112.],
                    [-22., 144., 180., 161.],
                ] {
                    let [left, right] = draw(l, t, r, b);
                    assert!((left.0 - host.left - PARTY_X as f32 * host.scale).abs() < 0.01);
                    assert!((right.0 - left.0 - PICKER_WIDTH as f32 * host.scale).abs() < 0.01);
                }
                let track = draw(68., 149., 168., 154.);
                let enter = draw(38., 149., 84., 154.);
                let leave = draw(146., 149., 192., 154.);
                assert_eq!(enter[0].0, track[0].0);
                assert_eq!(leave[1].0, track[1].0);
                assert!((enter[0].1 - 30. / 46.).abs() < 0.001);
                assert!((leave[1].1 - 22. / 46.).abs() < 0.001);
            }
        }
        swap_sheet(false);
        interface_size(100);
    }
    #[test]
    fn fusion_portraits_keep_the_guest_crop_and_cross_the_rails() {
        // Titania, Feng Huang, a multi-tile silhouette and two entrance poses.
        // Check the source boundaries, not just the visible centre of a face.
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let inv = BASE / aspect;
            for pct in [70, 90, 100] {
                interface_size(pct);
                swap_sheet(true);
                party_detail(true);
                for result in [false, true] {
                    fusion_materials(!result);
                    inheritance(result);
                    let draw = |bounds: [f32; 4], z: f32| {
                        let [l, t, r, b] = bounds;
                        let mut q = [[[0.; 4]; 16]; 4];
                        for (i, p) in q.iter_mut().enumerate() {
                            let right = i >= 2;
                            let down = i % 2 != 0;
                            p[0] = [
                                if right { r } else { l },
                                if down { b } else { t },
                                z / 256.,
                                1.,
                            ];
                            p[2] = [
                                if right { 1. } else { 0. },
                                if down { 1. } else { 0. },
                                0.,
                                0.,
                            ];
                        }
                        assert!(swap_quad(inv, 0x0100_0100, &mut q, bounds));
                        q
                    };
                    for bounds in [
                        [158., -16., 414., 240.],
                        [175., -12., 431., 244.],
                        [151., -16., 377., 240.],
                        [377., -16., 407., 240.],
                        [193., -12., 449., 244.],
                        [318., -12., 574., 244.],
                    ] {
                        let q = draw(bounds, 125.);
                        for (i, p) in q.iter().enumerate() {
                            let x = bounds[if i < 2 { 0 } else { 2 }];
                            assert!(((400. - p[0][0]) / inv - (400. - x)).abs() < 0.001);
                            assert_eq!(p[0][1], bounds[if i % 2 == 0 { 1 } else { 3 }]);
                            assert_eq!(p[0][2], 125. / 256.);
                            assert_eq!(p[2][..2], [(i / 2) as f32, (i % 2) as f32]);
                        }
                    }
                    let wing = draw([158., -16., 414., 240.], 125.);
                    let top = draw([-22., 0., 422., 13.], 127.);
                    let title = draw([-22., 11., 422., 35.], 127.);
                    let next = draw([368., 222., 384., 230.], 127.);
                    assert!(wing[0][0][1] < top[0][0][1]);
                    assert!(top[3][0][1] >= title[0][0][1]);
                    assert!(title[3][0][1] < next[0][0][1]);
                    if result {
                        assert_eq!(next[0][0][1], next[3][0][1]);
                    } else {
                        assert!(next[3][0][0] < wing[0][0][0]);
                        assert!(next[3][0][1] < 240.);
                    }
                }
                fusion_materials(false);
                swap_sheet(false);
            }
        }
        interface_size(100);
    }
    #[test]
    fn party_and_skill_tabs_share_the_guest_pose_throughout_a_slide() {
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut regs = [0; 1024];
        regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS] = 0x0100_0100;
        regs[REG_TEXTURE_CONFIG] = 1;
        for percent in [70, 85, 90, 100] {
            interface_size(percent);
            for aspect in [TALL, BASE, WIDE, ULTRA] {
                let inv = BASE / aspect;
                let draw = |left: f32, right: f32, y: f32, depth: f32| {
                    let mut q = [[[0.; 4]; 16]; 4];
                    for (i, p) in q.iter_mut().enumerate() {
                        p[0] = [if i < 2 { left } else { right }, y, depth / 256., 1.];
                    }
                    overlay(inv, &regs, &vs, &mut q);
                    q.map(|v| v[0])
                };
                swap_sheet(true);
                for detail in [false, true] {
                    party_detail(detail);
                    for dx in [245., 73., 0.] {
                        let body = draw(151. + dx, 377. + dx, -16., 125.);
                        let wing = draw(377. + dx, 407. + dx, -16., 125.);
                        assert_eq!(body[3], wing[0]);
                        // The wing extends behind the stats. Neither end
                        // should be clamped to the screen or to the rails.
                        for x in [121., 151., 377., 407.] {
                            for y in [-16., 0., 146., 240., 244.] {
                                let p = draw(x + dx, x + dx + 1., y, 125.)[0];
                                assert!(((400. - p[0]) / inv - (400. - x - dx)).abs() < 0.001);
                                assert_eq!(p[1], y);
                                assert_eq!(p[2], 125. / 256.);
                            }
                        }
                    }
                }
                let badge = draw(348., 380., 210., 45.);
                assert!(badge[3][0] < 200.);
                swap_sheet(false);
                assert!(draw(348., 380., 210., 45.)[0][0] > 200.);
            }
        }
        interface_size(100);
    }
    #[test]
    fn journal_keeps_glyphs_and_stamp_square_and_the_last_row_clickable() {
        use crate::game::{Page, View};
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let inv = BASE / aspect;
            let v = View {
                page: Page::List,
                mode: crate::journal::MODE,
                count: 10,
                ready: true,
                shortcuts: 27,
                ..Default::default()
            };
            for percent in [70, 90, 100] {
                interface_size(percent);
                let host = crate::ui::layout::Fit::for_view(v, percent).layout(
                    ((720. * aspect).round() as u32, 720),
                    aspect,
                    false,
                );
                let (x, y, w, h) = crate::controls::geometry(v);
                let transform = |l: f32, t: f32, r: f32, b: f32| {
                    let mut q = [[[0.; 4]; 16]; 2];
                    q[0][0] = [l, t, 0., 1.];
                    q[1][0] = [r, b, 0., 1.];
                    journal_quad(inv, false, &mut q, t, b);
                    let dx = (q[1][0][0] - q[0][0][0]) / inv / (r - l);
                    let dy = (q[1][0][1] - q[0][0][1]) / (b - t);
                    assert!((dx - dy).abs() < 0.0001);
                    q
                };
                let glyph = transform(0., 84., 16., 100.);
                let next = transform(0., 100., 16., 116.);
                assert!(glyph[0][0][0] / inv * 3. > host.left + (x + w + 20) as f32 * host.scale);
                assert!(glyph[1][0][1] < next[0][0][1]);
                let stamp = transform(262., 193., 408., 249.);
                assert!(stamp[1][0][1] <= 240. && stamp[1][0][0] <= 400.);
                let point = host
                    .point(
                        host.left + (x + w / 2) as f32 * host.scale,
                        host.top + (y + 10 * h - 1) as f32 * host.scale,
                    )
                    .unwrap();
                assert!(matches!(
                    crate::controls::hit_test(v, point),
                    Some(crate::controls::Intent::Row(9))
                ));
            }
        }
        interface_size(100);
    }

    #[test]
    fn demon_data_preserves_guest_crops_and_layers() {
        BOOK.set(BookPage::Data);
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let inv = BASE / aspect;
            for percent in [70, 90, 100] {
                interface_size(percent);
                let draw = |tex, l: f32, t: f32, r: f32, b: f32| {
                    let mut q = [[[0.; 4]; 16]; 4];
                    q[0][0] = [l, t, 125. / 256., 1.];
                    q[3][0] = [r, b, 125. / 256., 1.];
                    q[3][2] = [1., 1., 0., 0.];
                    assert!(book_quad(inv, tex, &mut q, [l, t, r, b]));
                    assert_eq!([q[0][0][1], q[3][0][1]], [t, b]);
                    assert_eq!(q[0][0][2], 125. / 256.);
                    assert!(((400. - q[3][0][0]) / inv - (400. - r)).abs() < 0.001);
                    assert_eq!(q[3][2], [1., 1., 0., 0.]);
                    assert!(((q[3][0][0] - q[0][0][0]) / inv - (r - l)).abs() < 0.001);
                    q
                };
                let a = draw(0x0100_0100, 98., 196., 146., 240.);
                let b = draw(0x0100_0100, 146., 86., 202., 240.);
                assert_eq!(a[3][0][0], b[0][0][0]);
                let full = draw(0x0100_0100, 146., -16., 402., 240.);
                assert!(full[3][0][0] >= 400.);
                let h = draw(0x0200_0100, -54., -8., 458., 248.);
                assert!(h[0][0][0] < full[0][0][0]);
                let mut end = 0.;
                for (left, right) in [(16., 58.), (188., 212.), (342., 384.)] {
                    let mut nav = [[[0.; 4]; 16]; 4];
                    nav[0][0] = [left, 219., 127. / 256., 1.];
                    nav[3][0] = [right, 235., 127. / 256., 1.];
                    assert!(book_quad(inv, 0, &mut nav, [left, 219., right, 235.]));
                    assert!(nav[0][0][0] > end);
                    end = nav[3][0][0];
                }
                assert!(end < a[0][0][0]);
            }
        }
        BOOK.set(BookPage::Closed);
        interface_size(100);
    }
    #[test]
    fn book_rows_keep_guest_proportions_and_the_figure_ends_at_the_page_rail() {
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let inv = BASE / aspect;
            for percent in [70, 90, 100] {
                interface_size(percent);
                for page in [BookPage::List, BookPage::Data, BookPage::Quote] {
                    BOOK.set(page);
                    for y in [38., 42., 61., 80., 112., 176., 192., 205.] {
                        let mut q = [[[0.; 4]; 16]; 4];
                        q[0][0] = [60., y, 40. / 256., 1.];
                        q[3][0] = [70., y + 10., 40. / 256., 1.];
                        assert!(book_quad(inv, 0, &mut q, [60., y, 70., y + 10.]));
                        let dx = (q[3][0][0] - q[0][0][0]) / inv;
                        let dy = q[3][0][1] - q[0][0][1];
                        assert!(dx > 0. && (dx - dy).abs() < 0.0001);
                    }
                }
                book_split_bust(Some(BookPose {
                    bounds: [169., -16., 400., 176.],
                    framed: true,
                }));
                let draw = |l: f32, t: f32, r: f32, b: f32| {
                    let mut q = [[[0.; 4]; 16]; 4];
                    q[0][0] = [l, t, 125. / 256., 1.];
                    q[3][0] = [r, b, 125. / 256., 1.];
                    q[3][2][1] = 1.;
                    assert!(book_quad(inv, 0x01000100, &mut q, [l, t, r, b]));
                    q
                };
                let main = draw(202., -16., 402., 240.);
                let side = draw(146., 86., 202., 240.);
                let rail = 120. + 99. / inv.max(1.);
                assert!((main[3][0][1] - rail).abs() < 0.001);
                assert_eq!(main[0][0][0], side[3][0][0]);
                assert!((side[3][0][1] - rail).abs() < 0.001);
                assert!(main[3][0][0] <= 400.);
                assert!((0.74..=1.001).contains(&main[3][2][1]));
                book_split_bust(None);
            }
        }
        BOOK.set(BookPage::Closed);
        interface_size(100);
    }

    #[test]
    fn compendium_keeps_split_portraits_connected_and_wallet_fixed() {
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut regs = [0; 1024];
        regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        regs[REG_TEXTURE_CONFIG] = 1;
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            let draw = |x: f32, y: f32, z: f32| {
                let mut q = [[[0.; 4]; 16]; 4];
                for p in &mut q {
                    p[0] = [x, y, z, 1.];
                }
                q[1][0][0] = 202.;
                overlay(BASE / aspect, &regs, &vs, &mut q);
                q.map(|v| v[0])
            };
            use crate::game::{Page, View};
            let view = View {
                page: Page::List,
                mode: crate::fusion::BOOK,
                ready: true,
                ..View::default()
            };
            let wallet = draw(259., 19., 245. / 256.);
            let mido = draw(30., 175., 0.);
            for percent in [70, 90, 100] {
                interface_size(percent);
                compendium(view);
                assert_eq!(wallet, draw(259., 19., 245. / 256.));
                assert_eq!(mido, draw(30., 175., 0.));
                let foot = draw(146., 86., 125. / 256.);
                let body = draw(202., 86., 125. / 256.);
                let toe = draw(98., 196., 125. / 256.);
                let w = (720. * aspect).round() as u32;
                let host =
                    crate::ui::layout::Fit::for_view(view, percent).layout((w, 720), aspect, false);
                let at = |p: f32| p * w as f32 / 400.;
                let right = host.left + crate::controls::BOOK_ART_X as f32 * host.scale;
                assert_eq!(foot[1], body[0]);
                // A fixed x in guest pixels doesn't track the end of the
                // middle column when either UI scale or aspect changes.
                assert!(at(toe[0][0]) >= right);
                assert!(foot[0][0] > toe[0][0]);
                assert!(at(draw(190., 79., 40. / 256.)[0][0]) < right);
                compendium(View {
                    ready: false,
                    ..view
                });
                assert!(draw(150., 79., 40. / 256.).iter().all(|p| p[0] == 0.));
                assert_eq!(mido, draw(30., 175., 0.));
                compendium(View::default());
            }
            interface_size(100);
        }
    }

    #[test]
    fn partner_profile_stays_above_the_grid_and_beside_the_figure() {
        use crate::game::{Page, View};
        let v = View {
            page: Page::List,
            mode: crate::camp::PARTNER,
            count: 7,
            ..Default::default()
        };
        let (x, y, w, h) = crate::controls::geometry(v);
        assert!(
            w * i32::from(crate::controls::partner_cols(v.count)) <= crate::controls::PARTNER_WIDTH
        );
        for aspect in [TALL, BASE, WIDE, ULTRA] {
            for pct in [70, 90, 100] {
                interface_size(pct);
                let width = (720. * aspect).round() as u32;
                let host =
                    crate::ui::layout::Fit::for_view(v, pct).layout((width, 720), aspect, false);
                let draw = |l, t, r, b, z: f32| {
                    let mut q = [[[0.; 4]; 16]; 2];
                    q[0][0] = [l, t, z / 256., 1.];
                    q[1][0] = [r, b, z / 256., 1.];
                    assert!(partner_quad(BASE / aspect, &mut q, [l, t, r, b]));
                    q.map(|v| (v[0][0] * width as f32 / 400., v[0][1] * 3.))
                };
                let [a, edge] = draw(146., 0., 400., 254., 125.);
                assert!((edge.0 - width as f32).abs() < 0.1);
                assert!(((edge.0 - a.0) - (edge.1 - a.1)).abs() < 0.1);
                let [tl, br] = draw(2., 85., 244., 157., 130.);
                assert!((tl.0 - host.left - x as f32 * host.scale).abs() < 0.1);
                assert!((br.0 - tl.0 - (br.1 - tl.1) * 242. / 72.).abs() < 0.1);
                assert!(
                    br.0 < host.left + (x + crate::controls::PARTNER_WIDTH) as f32 * host.scale
                );
                assert!(br.1 < host.top + y as f32 * host.scale);
                let [prev, label] = draw(368., 222., 384., 230., 127.);
                assert!(((label.0 - prev.0) - 2. * (label.1 - prev.1)).abs() < 0.1);
                let center = 360. + 106. * 3. * (aspect / BASE).min(1.);
                assert!(((label.1 + prev.1) * 0.5 - center).abs() < 0.1);
                assert!(label.0 < width as f32 / 2. + 60.);
                assert!(host.top + (y + 2 * h + 82) as f32 * host.scale < 219. * 3.);
            }
        }
        interface_size(100);
    }

    #[test]
    fn field_signs_use_projected_bounds_without_changing_the_draw() {
        let mut vs = ShaderUnit::default();
        let mut regs = [0; 1024];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS] = 0x0100_0040;
        vs.float_uniforms[0] = [0., 1., 0., 0.];
        vs.float_uniforms[1] = [1., 0., 0., 0.];
        vs.float_uniforms[3] = [0., 0., 1., 0.];
        let sign = |x: f32, z: f32| {
            [(x, 56.), (x, 8.), (x - 160., 56.), (x - 160., 8.)].map(|(x, y)| {
                let mut v = [[0.; 4]; 16];
                v[0] = [x, y, z, 1.];
                v
            })
        };
        for aspect in [BASE, TALL, WIDE, ULTRA] {
            let inv = BASE / aspect;
            for (x, z, expected) in [(40., 200., true), (175., 200., false), (40., -200., false)] {
                let mut quad = sign(x, z);
                overlay(inv, &regs, &vs, &mut quad);
                assert_eq!(quad, sign(x, z));
                assert_eq!(take_field_sign(), expected);
                assert!(!take_field_sign());
            }
        }
        regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS] = 0x0020_0020;
        overlay(1., &regs, &vs, &mut sign(40., 200.));
        assert!(!take_field_sign());
    }

    #[test]
    fn mapper_prompt_exits_without_hiding_the_next_destination() {
        use crate::game::{Page, View};
        let mut vs = ShaderUnit::default();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut regs = [0; 1024];
        regs[REG_TEXTURE_CONFIG] = 1;
        let visible = |top: f32, layer: f32| {
            let mut q = [[[0.; 4]; 16]; 4];
            q[0][0] = [68., top, layer / 256., 1.];
            q[3][0] = [76., top + 16., layer / 256., 1.];
            q[1] = q[3];
            q[2] = q[0];
            overlay(1., &regs, &vs, &mut q);
            q[0][0][0] != q[3][0][0]
        };
        let mut view = View {
            page: Page::Field,
            mode: 1,
            ..View::default()
        };
        mapper(view);
        assert!(!visible(219., 55.));
        assert!(visible(219., 56.));
        assert!(visible(180., 55.));
        view.mode = 0;
        for i in 0..12 {
            mapper(view);
            if i < 10 {
                assert!(!visible(223. + (i / 2) as f32 * 4., 55.));
            }
        }
        assert!(visible(219., 55.));
    }

    #[test]
    fn field_events_are_consumed_once_and_only_on_the_top_screen() {
        let mut vs = ShaderUnit::default();
        let regs = [0; 1024];
        let mut quad = [[[0.; 4]; 16]; 4];
        quad[0][0] = [259., 39., 0., 1.];
        quad[1][0] = [387., 51., 0., 1.];
        quad[2] = quad[1];
        quad[3] = quad[0];
        sync_hud(false, 0.);
        overlay(1., &regs, &vs, &mut quad);
        assert_eq!(sync_hud(false, 0.), (false, false));
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        overlay(1., &regs, &vs, &mut quad);
        assert_eq!(sync_hud(false, 0.), (true, false));
        quad[0][0] = [0., 0., 0., 1.];
        quad[1][0] = [150., 22., 0., 1.];
        quad[2] = quad[1];
        quad[3] = quad[0];
        overlay(BASE / WIDE, &regs, &vs, &mut quad);
        assert_eq!(sync_hud(false, 0.), (false, true));
        assert_eq!(sync_hud(false, 0.), (false, false));
    }
    #[test]
    fn compensate_glyphs_but_keep_scene_and_other_projections() {
        let mut vs = ShaderUnit::default();
        let mut regs = [0; 1024];
        regs[REG_TEXTURE_CONFIG] = 1;
        let quad = |w: f32, h: f32| {
            [(0., 0.), (w, 0.), (0., h), (w, h)].map(|(x, y)| {
                let mut v = [[0.; 4]; 16];
                v[0] = [x, y, 0., 1.];
                v[2] = [x / w, y / h, 0., 1.];
                v
            })
        };
        let mut glyph = quad(12., 16.);
        overlay(BASE / ULTRA, &regs, &vs, &mut glyph);
        assert_eq!(glyph, quad(12., 16.));
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut tall = quad(12., 16.);
        overlay(BASE / TALL, &regs, &vs, &mut tall);
        assert_eq!(tall[0][0][0], 0.);
        assert!(((tall[2][0][1] - tall[0][0][1]) * BASE / TALL - 16.).abs() < 0.0001);
        let mut resolve = quad(400., 240.);
        overlay(BASE / TALL, &regs, &vs, &mut resolve);
        assert_eq!(resolve, quad(400., 240.));
        for aspect in [WIDE, ULTRA] {
            let mut glyph = quad(12., 16.);
            overlay(BASE / aspect, &regs, &vs, &mut glyph);
            assert!(((glyph[1][0][0] - glyph[0][0][0]) * aspect / BASE - 12.).abs() < 0.0001);
            let mut capture = quad(400., 240.);
            overlay(BASE / aspect, &regs, &vs, &mut capture);
            assert_eq!(capture, quad(400., 240.));
            let mut bar = quad(400., 16.);
            overlay(BASE / aspect, &regs, &vs, &mut bar);
            assert_eq!(bar[1][0][0], 400.);
            assert!((bar[1][2][0] - bar[0][2][0] - BASE / aspect).abs() < 0.0001);
        }
    }
}
