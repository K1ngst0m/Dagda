//! Change the game's perspective at camera setup and at direct matrix construction.
use zakuro_aot::{AotExecContext, OverrideFn, PluginState};
pub const BASE: f32 = 400. / 240.;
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
    if aspect > BASE && matches_top(f32::from_bits(*cpu.vfp.add(s))) {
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
        for x in [4. / 3., WIDE, ULTRA, f32::NAN] {
            assert!(!matches_top(x))
        }
    }
}
