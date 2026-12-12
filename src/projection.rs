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

/// The game's orthographic top matrix is pivoted. Its second row maps
/// horizontal pixel positions to 1 - x/200. Screen captures, scene resolves
/// and fades need the whole viewport. Text and sprites use a centred plane.
pub fn overlay(
    inverse: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE_CONFIG;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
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
    let solid = regs[REG_TEXTURE_CONFIG] & 1 == 0;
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
