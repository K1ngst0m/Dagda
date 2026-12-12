//! An opt-in, bounded script runs at the battle-result wallet call only.
//! No guest pointers, filesystem bindings, wall time or native modules.
use crate::Result;
use rhai::{Engine, Scope, AST};
use std::cell::RefCell;
use zakuro_aot::{AotExecContext, OverrideFn};

pub const REWARD_PC: u32 = 0x4a0ef8;
const BATTLE_RETURN: u32 = 0x20593c;
pub struct Reward {
    engine: Engine,
    program: AST,
    number: i64,
    disabled: bool,
}
impl Reward {
    pub fn new(source: &str) -> Result<Self> {
        if source.len() > 32768 {
            return Err("Payout script exceeds 32 KiB".into());
        }
        let mut engine = Engine::new();
        engine
            .set_max_operations(20_000)
            .set_max_call_levels(12)
            .set_max_array_size(256)
            .set_max_string_size(2048)
            .set_max_map_size(32)
            .set_max_expr_depths(32, 16)
            .disable_symbol("eval")
            .disable_symbol("print")
            .disable_symbol("debug");
        let program = engine.compile(source)?;
        Ok(Self {
            engine,
            program,
            number: 0,
            disabled: false,
        })
    }
    fn apply(&mut self, original: i32) -> i32 {
        if self.disabled || original < 0 {
            return original;
        }
        self.number += 1;
        let mut scope = Scope::new();
        scope
            .push_constant("original", i64::from(original))
            .push_constant("settlement", self.number)
            .push_constant("minimum", 0i64)
            .push_constant("maximum", 999_999_999i64);
        match self
            .engine
            .eval_ast_with_scope::<i64>(&mut scope, &self.program)
        {
            Ok(v) if (0..=999_999_999).contains(&v) => {
                log::info!("battle reward #{}: {} -> {}", self.number, original, v);
                v as i32
            }
            invalid => {
                log::warn!("Disabling payout script after invalid result {invalid:?}");
                self.disabled = true;
                original
            }
        }
    }
}
thread_local! {static REWARD:RefCell<Option<Reward>>=const{RefCell::new(None)};}
pub fn install(rule: Option<Reward>) {
    REWARD.with(|r| *r.borrow_mut() = rule);
}
unsafe fn intercept(ec: *mut AotExecContext, body: *const u8) {
    let cpu = &mut (*ec).ctx;
    cpu.r[15] = REWARD_PC;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    if cpu.r[14] == BATTLE_RETURN {
        let original = cpu.r[0] as i32;
        cpu.r[0] = std::panic::catch_unwind(|| {
            REWARD.with(|r| {
                r.borrow_mut()
                    .as_mut()
                    .map_or(original, |s| s.apply(original))
            })
        })
        .unwrap_or(original) as u32;
        (*ec).plugin_state.0[3] = (*ec).plugin_state.0[3].wrapping_add(1);
    }
    let call: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    cpu.depth += 1;
    call(ec, body);
    (*ec).ctx.depth -= 1;
}
#[cfg(target_arch = "x86_64")]
pub unsafe extern "sysv64" fn hook(ec: *mut AotExecContext, body: *const u8) {
    intercept(ec, body)
}
#[cfg(target_arch = "aarch64")]
pub unsafe extern "C" fn hook(ec: *mut AotExecContext, body: *const u8) {
    intercept(ec, body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_rewards_preserve_original() {
        let mut f = Reward::new("if settlement == 1 { original + 25 } else { -1 }").unwrap();
        assert_eq!(f.apply(4), 29);
        assert_eq!(f.apply(7), 7);
        assert!(f.disabled);
        let mut slow = Reward::new("loop {}").unwrap();
        assert_eq!(slow.apply(11), 11);
    }
}
