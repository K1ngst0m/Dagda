//! Activate only the Mapper action of the field controller. The guest checks
//! unlocks and input locks before this call, and owns pausing, changing
//! floors, loading atlases, the destination and returning to the field.
use std::cell::Cell;
use zakuro_aot::{AotExecContext, OverrideFn};
use zakuro_core::services::hid::PadState as Pad;

pub const PC: u32 = 0x4d0420;
const MAPPER_RETURN: u32 = 0x489568;
thread_local! {static REQUEST:Cell<bool> = const {Cell::new(false)};}
#[derive(Default)]
pub struct Actions {
    trigger: bool,
    frames: u8,
}
impl Actions {
    pub fn update(&mut self, enabled: bool, toggle: bool, buttons: &mut Pad) {
        let trigger = buttons.contains(Pad::ZL);
        if !enabled {
            self.frames = 0;
        } else {
            buttons.remove(Pad::ZL);
            if toggle || (trigger && !self.trigger) {
                self.frames = 5;
            }
        }
        self.trigger = trigger;
        REQUEST.set(self.frames > 0);
        self.frames = self.frames.saturating_sub(1);
    }
    pub fn finish(&mut self) {
        if !REQUEST.replace(false) {
            self.frames = 0;
        }
    }
}
unsafe fn run(ec: *mut AotExecContext, body: *const u8) {
    let cpu = &mut (*ec).ctx;
    cpu.r[15] = PC;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let mapper = cpu.r[14] == MAPPER_RETURN;
    let enter: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    cpu.depth += 1;
    enter(ec, body);
    (*ec).ctx.depth -= 1;
    if mapper && REQUEST.replace(false) {
        (*ec).ctx.r[0] = 1;
    }
}
#[cfg(target_arch = "x86_64")]
pub unsafe extern "sysv64" fn hook(ec: *mut AotExecContext, body: *const u8) {
    run(ec, body)
}
#[cfg(target_arch = "aarch64")]
pub unsafe extern "C" fn hook(ec: *mut AotExecContext, body: *const u8) {
    run(ec, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consumed_once_and_cancelled_on_exit() {
        let mut a = Actions::default();
        let mut b = Pad::ZL;
        a.update(true, false, &mut b);
        assert!(b.is_empty());
        assert!(REQUEST.replace(false));
        a.finish();
        b = Pad::ZL;
        a.update(true, false, &mut b);
        assert!(!REQUEST.get());
        a.update(true, true, &mut b);
        assert!(REQUEST.get());
        a.update(false, false, &mut b);
        assert!(!REQUEST.get());
    }
}
